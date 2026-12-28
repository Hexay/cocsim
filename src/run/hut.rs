//! Spawns the defenders that come out of buildings, on a timer during logic sub-steps.
use super::alloc::{Ask, BirthAlloc};
use super::birth::{build_troop, def_gid, level_mgr, stage};
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_move::lay_paths;
use super::tally::Tally;
use crate::image::{Image, Obj, RUN_HEAP};
use crate::hut_defenders::{Defenders, defenders, may_spawn, spawn_point, spawned};
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::{Memory, Overlay};
use crate::re_home::re_home;
use crate::troop_place::Place;

const CHARACTER: u8 = 0;
const BUILDING: u8 = 3;
/// Seconds between two spawns from one building.
const SPAWN_GAP_S: i64 = 1;

#[derive(Clone)]
struct Hut {
    bld: Ptr,
    defs: Defenders,
    /// +0x48
    spawned: i32,
    /// Sub-step at which the spawn timer ends.
    wait_until: Option<i32>,
}

#[derive(Clone, Default)]
pub struct HutTrack {
    huts: Vec<Hut>,
    /// (building, its defenders) in spawn order
    homes: Vec<(Ptr, Vec<Ptr>)>,
    /// seeding stops, tallied at the first tick
    stops: Vec<String>,
}

impl HutTrack {
    /// Every building with defenders at its level, in object id order (the GOM's load order).
    pub fn seeded(img: &mut Image, overlay: &Overlay) -> Self {
        let mut blds: Vec<(u32, Ptr)> = img.objs.iter().filter(|(_, o)| o.pool == BUILDING && o.bytes.len() >= 0x34)
            .map(|(a, o)| (u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()), *a)).collect();
        blds.sort_unstable();
        let mut t = HutTrack::default();
        for (_, bld) in blds {
            let mut found = None;
            if let Err(e) = stage(img, overlay, |c| {
                found = defenders(c, bld)?;
                Ok(())
            }) {
                t.stops.push(format!("hut defender: {}", e.0));
            }
            t.huts.extend(found.map(|defs| Hut { bld, defs, spawned: 0, wait_until: None }));
        }
        t
    }

    /// Returns the objects built.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(&mut self, img: &mut Image, m: u32, al: &dyn BirthAlloc, overlay: &Overlay,
                tally: &mut Tally) -> Vec<Ptr> {
        let mut born = Vec::new();
        self.stops.drain(..).for_each(|s| tally.tick(&s));
        if m & 3 != 0 || self.huts.is_empty() {
            return born;
        }
        let mut huts = std::mem::take(&mut self.huts);
        huts.retain_mut(|h| h.spawned < h.defs.count && spawn(h, img, m, al,overlay, tally, &mut born, &mut self.homes));
        self.huts = huts;
        born
    }

    /// Lays new waypoint loops for every building's defenders, each seeing the ones laid before it.
    pub fn re_home(&mut self, img: &mut Image, al: &dyn BirthAlloc, overlay: &Overlay, tally: &mut Tally) {
        for (bld, defenders) in &self.homes {
            for (i, &ch) in defenders.iter().enumerate() {
                let Some(o) = img.objs.get(&ch).filter(|o| o.bytes.len() >= 0x60) else { continue };
                let mov = u64::from_le_bytes(o.bytes[0x58..0x60].try_into().unwrap()) & ADDR_MASK;
                let list = al.word(mov + 0x28).unwrap_or(0) & ADDR_MASK;
                let t = img.clone();
                let mut env = BattleEnv::new(Memory::new(img, overlay, None));
                (env.hp_t, env.t1, env.births) = (Some(&t), Some(&t), true);
                let r = env.attempt(|c| re_home(c, mov, *bld, i as i32, list));
                let (writes, paths) = (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.laid));
                drop(env);
                let points = match r {
                    Ok(p) if list != 0 => p,
                    Ok(_) => continue,
                    Err(e) => {
                        tally.tick(&format!("reveal 7080: re-home: {}", e.0));
                        continue;
                    }
                };
                writes.into_iter().for_each(|(a, b)| {
                    img.poke(a & !SHADOW, b);
                });
                lay_paths(img, paths);
                let bytes = points.iter().flat_map(|p| [p.0, p.1]).flat_map(i32::to_le_bytes).collect();
                img.objs.insert(list, Obj { pool: RUN_HEAP, bytes });
                tally.tick("reveal 7080: defender re-homed");
            }
        }
    }
}

/// One component tick; false when the hut is done (or stopped).
#[allow(clippy::too_many_arguments)]
fn spawn(h: &mut Hut, img: &mut Image, m: u32, al: &dyn BirthAlloc, overlay: &Overlay, tally: &mut Tally, born: &mut Vec<Ptr>, homes: &mut Vec<(Ptr, Vec<Ptr>)>) -> bool {
    let now = m as i32;
    // seconds left on the timer, rounded up
    if h.wait_until.is_some_and(|end| end > now && ((end - now) as i64 * 16 + 999) / 1000 > 0) {
        return true;
    }
    let mut gate = (false, (0, 0));
    if let Err(e) = stage(img, overlay, |c| {
        gate = (may_spawn(c, h.bld)?, spawn_point(c, h.bld)?);
        Ok(())
    }) {
        tally.tick(&format!("hut defender: {}", e.0));
        return false;
    }
    if !gate.0 {
        return true;
    }
    // Alternates between the two defender types when there is a second one.
    let gid = h.defs.chars[if h.defs.chars[1] != 0 { (h.spawned & 1) as usize } else { 0 }];
    let data = img.defs.keys().copied().find(|&a| def_gid(img, a) == Some(gid));
    let (Some((level, mgr)), Some(data)) = (level_mgr(img), data) else {
        tally.tick("hut defender: no level / ObjMgr / data head");
        return false;
    };
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: gid }) else {
        tally.tick("hut defender: no birth record");
        return false;
    };
    let (x, y) = gate.1;
    let p = Place { data, level, lvl: h.defs.lvl, x, y, team: 1, release: true, th_pct: None };
    let bld = h.bld;
    if let Err(e) = build_troop(img, overlay, al,&b, &p, mgr, |c| spawned(c, &b, bld, data), born) {
        tally.tick(&format!("hut defender: {}", e.0));
        return false;
    }
    tally.tick("hut defender: built");
    match homes.iter_mut().find(|e| e.0 == bld) {
        Some(e) => e.1.push(b.ch),
        None => homes.push((bld, vec![b.ch])),
    }
    h.spawned += 1;
    // An expired timer restarts.
    if h.spawned < h.defs.count && h.wait_until.is_none_or(|end| end <= now) {
        h.wait_until = Some(now + ((SPAWN_GAP_S * 1000) >> 4) as i32);
    }
    h.spawned < h.defs.count
}
