//! Inputs for re-planning a unit's path: the A* result, the walls on the way and the goal position.
use super::env::BattleEnv;
use super::env_move::footprint_free;
use crate::image::{Image, RUN_HEAP};
use crate::follow_leg::{Waypoints, follow_source};
use crate::hit::HitCalls;
use crate::home_walk::HomeCalls;
use crate::mem::{Mem, Ptr, R, missing};
use crate::path_plan::PlanCalls;
use crate::patrol_points::{Footprint, footprint, patrol_points};
use crate::siege_target::siege_target;
use crate::waypoint_leg::{LegCalls, home_loop_points};

const MOVE_RNG: u8 = 34;
/// Each hero level's patrol radius, converted to game distance units.
const DATA_PATROL: u64 = 0x10400;

fn word(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Stores the movement LogicRandom states a pass left as MoveRng records (state word +0).
pub fn keep_move_rngs(img: &mut Image, rngs: Vec<(Ptr, u32)>) {
    for (mov, s) in rngs {
        let rec = img.synth.get_or_insert_with(mov | 3, ||crate::image::Obj { pool: MOVE_RNG, bytes: vec![0; 4] });
        rec.pool = MOVE_RNG;
        rec.bytes[0..4].copy_from_slice(&s.to_le_bytes());
    }
}

/// The base's hero flag of the mover's hero (by HeroData GlobalID).
fn hero_flag(env: &mut BattleEnv, mov: Ptr) -> R<Option<[i32; 4]>> {
    let owner = env.ptr(mov, 8, "mov+0x8 owner")?;
    let def = env.ptr(owner, 0x18, "obj+0x18 data")?;
    let gid = env.m.img.defs.get(&def).filter(|d| d.len() >= 0x1c).map(|d| u32::from_le_bytes(d[0x18..0x1c].try_into().unwrap()));
    Ok(gid.and_then(|g| env.m.overlay.hero_flags.get(&g)).copied())
}

impl LegCalls for BattleEnv<'_> {
    /// The run's own list (hut.rs `re_home`), else a builder's loop rebuilt from its seed (Overlay
    /// `wander_steps`) round its home +0x118.
    fn loop_points(&mut self, mov: Ptr) -> R<Vec<(i32, i32)>> {
        let list = self.ptr(mov, 0x28, "mov+0x28 waypoint list")?;
        if let Some(o) = self.m.img.objs.get(&list).filter(|o| o.pool == RUN_HEAP) {
            return Ok(o.bytes.chunks_exact(8).map(|b| (word(b, 0), word(b, 4))).collect());
        }
        let owner = self.ptr(mov, 8, "mov+0x8 owner")?;
        let gid = self.i32(owner, 0x30, "char+0x30 gid")? as u32;
        let Some(&step) = self.m.overlay.wander_steps.get(&gid) else {
            return missing(format!("waypoint list [mov+0x28] of {gid} (no wander seed)"));
        };
        let home = self.ptr(mov, 0x118, "mov+0x118 home")?;
        if home == 0 {
            return missing("waypoint list [mov+0x28] without a home");
        }
        home_loop_points(self, home, step)
    }
}

impl HomeCalls for BattleEnv<'_> {
    /// A follow object that is not in the battle is the hero's flag, taken at the centre of its footprint.
    fn follow_centre(&mut self, mov: Ptr, follow: Ptr) -> R<(i32, i32)> {
        if self.m.img.objs.contains_key(&follow) {
            return Ok((crate::vt::x(self, follow)?, crate::vt::y(self, follow)?));
        }
        match hero_flag(self, mov)? {
            Some([x, y, w, h]) => Ok(((x << 9) + (w << 8), (y << 9) + (h << 8))),
            None => missing("no recorded follow object +0x168"),
        }
    }

    /// Every character, ordered by id.
    fn side_characters(&mut self, _: Ptr) -> R<Vec<Ptr>> {
        let mut v: Vec<(u32, Ptr)> = self.m.img.objs.of_pool(0).filter(|(_, o)| o.bytes.len() >= 0x60)
            .map(|(a, o)| (u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()), *a)).collect();
        v.sort();
        Ok(v.into_iter().map(|(_, a)| a).collect())
    }
}

impl PlanCalls for BattleEnv<'_> {
    /// Every building, in the storage order of their hitpoint components.
    fn side_buildings(&mut self, _: Ptr) -> R<Vec<Ptr>> {
        let pool = self.m.img.objs.pool(3);
        let mut v = Vec::with_capacity(pool.len());
        for &b in pool.iter() {
            let hp = crate::object::hitpoint_getter(self, b)?;
            v.push((if hp == 0 { b } else { hp }, b));
        }
        v.sort();
        Ok(v.into_iter().map(|(_, b)| b).collect())
    }

    /// A follow object that is not in the battle is taken to be the hero's flag, when the base has one.
    fn follow_source(&mut self, mov: Ptr, follow: Ptr) -> R<Option<Waypoints>> {
        if self.m.img.objs.contains_key(&follow) {
            return follow_source(self, follow);
        }
        if hero_flag(self, mov)?.is_some() {
            return Ok(Some(Waypoints::Object));
        }
        missing("no recorded follow object +0x168")
    }

    fn path_answer(&mut self, mov: Ptr, goal: (i32, i32), exact: bool) -> R<Vec<(i32, i32)>> {
        self.ported_path(mov, goal, exact)
    }

    fn goal_answer(&mut self, mov: Ptr, t: Ptr, r: i32) -> R<bool> {
        crate::goal_ground::ground_goal(self, mov, t, r)
    }

    fn path_walls(&mut self, mov: Ptr) -> R<i32> {
        self.i32(mov, 0xcc, "mov+0xcc wall count")
    }

    /// The next wall on the path. The list is stored with the next wall last.
    fn last_wall(&mut self, mov: Ptr) -> R<Ptr> {
        Ok(self.walls(mov)?.last().map_or(0, |w| w.0))
    }

    fn cut_walls(&mut self, mov: Ptr, cut: i32) -> R<()> {
        let w = self.walls(mov)?;
        self.set_walls(mov, crate::price::cut_walls(&w, cut))
    }

    fn add_wall(&mut self, mov: Ptr, wall: Ptr) -> R<()> {
        let mut w = self.walls(mov)?;
        w.push((wall, 0));
        self.set_walls(mov, w)
    }

    fn wall_retarget(&mut self, combat: Ptr, wall: Ptr) -> R<()> {
        siege_target(self, combat, wall)
    }

    /// A hero's patrol circles its flag or its hero building, using the hero's own patrol radius.
    fn waypoint_list(&mut self, mov: Ptr, follow: Ptr, src: Waypoints) -> R<Vec<(i32, i32)>> {
        let owner = self.ptr(mov, 8, "mov+0x8 owner")?;
        let fp = match src {
            Waypoints::Comp10 => footprint(self, follow)?,
            Waypoints::Object => {
                let Some([x, y, w, h]) = hero_flag(self, mov)? else {
                    return missing("hero flag of the follower (raid base)");
                };
                Footprint { x: x << 9, y: y << 9, w, h }
            }
            Waypoints::Comp23 => {
                let list = crate::guardian::patrol_list(self, follow)?;
                return match self.m.img.objs.get(&list).filter(|o| o.pool == RUN_HEAP) {
                    Some(o) => Ok(o.bytes.chunks_exact(8).map(|b| (word(b, 0), word(b, 4))).collect()),
                    None => missing("no recorded waypoint list of component 23"),
                };
            }
        };
        let combat = self.ptr(owner, 0x40, "char+0x40 combat")?;
        let data = self.ptr(combat, 0x18, "combat+0x18 data")?;
        let radius = self.m.data_pseudo(data, DATA_PATROL, "HeroData+0x548 PatrolRadius")? as i32;
        patrol_points(&mut |sx, sy| self.load_passable(sx, sy), radius, fp)
    }

    /// The state this pass left, else the MoveRng record at t (pool 34, key mov | 3).
    fn move_rng(&mut self, mov: Ptr) -> R<Option<u32>> {
        if let Some(&(_, s)) = self.move_rngs.iter().rev().find(|(m, _)| *m == mov) {
            return Ok(Some(s));
        }
        Ok(self.hp_t.and_then(|t| t.synth.get(&(mov | 3))).filter(|o| o.pool == MOVE_RNG && o.bytes.len() >= 4)
            .map(|rec| word(&rec.bytes, 0) as u32))
    }
    fn set_move_rng(&mut self, mov: Ptr, s: u32) -> R<()> {
        self.move_rngs.push((mov, s));
        Ok(())
    }
    /// The image at t: the driver steps the level counters into t + 1 before the passes run.
    fn frame_sub_step(&mut self, level: Ptr) -> R<i32> {
        match self.hp_t.and_then(|t| t.objs.get(&level)).filter(|o| o.bytes.len() >= 0x64) {
            Some(o) => Ok(word(&o.bytes, 0x60)),
            None => missing("level+0x60 at t"),
        }
    }

    fn load_passable(&mut self, sx: i32, sy: i32) -> R<bool> {
        footprint_free(self, sx, sy, false)
    }
    fn siege_crash(&mut self, hp: Ptr) -> R<()> {
        self.attempt(|e| {
            if e.hp_i32(hp, 0x20, "hp+0x20 hp")? > 0 {
                e.set_hp_i32(hp, 0x20, 0, "no hp+0x20 hp word (self-destruct)")?;
                HitCalls::death(e, hp)?;
            }
            Ok(())
        })
    }
}
