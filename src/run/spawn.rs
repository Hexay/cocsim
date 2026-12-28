//! Units summoned by a living character, such as Witch skeletons, or released by an ability, such as Yetimites. They
//! are built after the combat updates.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_move::lay_paths;
use super::alloc::BirthAlloc;
use super::birth::def_gid;
use super::death::{child, newborn_pass};
use super::tally::Tally;
use crate::ability_boost::updates;
use crate::ability_spawn::ability_spawn;
use crate::ability_update::update;
use crate::clocks::clock_step;
use crate::hit_spell::HitCast;
use crate::object::modifier_lookup;
use crate::check_spawning::{Args, Kid, check_spawning, summon_troop};
use crate::split::inherit_of;
use crate::image::Image;
use crate::death_spawn::secondary_of;
use crate::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use crate::move_step::{move_substep, sync_position};
use crate::memory::{Memory, Overlay, data_ctx};
use crate::subtick::subtick;

const CHARACTER: u8 = 0;
use std::collections::HashMap;

/// Overlay column holding the id of the summoned troop.
const DATA_SUMMON_GID: u64 = 0x11000;

fn datas(img: &Image) -> HashMap<u32, Ptr> {
    img.defs.keys().filter_map(|&a| def_gid(img, a).map(|g| (g, a))).collect()
}

impl BattleEnv<'_> {
    pub(super) fn plan_summon(&mut self, combat: Ptr, owner: Ptr) -> R<()> {
        let all = datas(self.m.img);
        let ld = self.ptr(combat, 0x18, "combat+0x18 data")?;
        let gid = self.m.data_pseudo(ld, DATA_SUMMON_GID, "AttackerItemData SummonTroop gid")? as u32;
        let Some(&sd) = all.get(&gid) else { return missing(format!("SummonTroop CharacterData {gid} (no head)")) };
        let pattern = self.i32(ld, 0x1a8, "data+0x1a8 SummonPattern")?;
        let pdata = self.ptr(owner, 0x18, "char+0x18 data")?;
        let secondary = secondary_of(self, pdata, &all)?;
        let kids = self.attempt(|e| summon_troop(e, combat, owner, secondary, Some((sd, gid)), pattern))?;
        self.spawns.extend(kids.into_iter().map(|k| (owner, k)));
        Ok(())
    }

    /// Spawns a child where a projectile lands. The child takes the source's share of health.
    pub(super) fn plan_landing(&mut self, src: Ptr, x: i32, y: i32) -> R<()> {
        let (mut kids, secondary) = self.secondary_kids(src, (x, y), 0)?;
        if let (Some(k), Some((kd, _))) = (kids.last_mut(), secondary) {
            k.inherit = inherit_of(self, kd, src)?;
        }
        self.spawns.extend(kids.into_iter().map(|k| (src, k)));
        Ok(())
    }

    /// Queues `n` secondary troops of a damaged character.
    pub(super) fn plan_damaged(&mut self, ch: Ptr, n: i32) -> R<()> {
        if !self.births && !self.hatch_births {
            return missing("unsupported units released by damage in a stage that builds none");
        }
        let at = (crate::vt::x(self, ch)?, crate::vt::y(self, ch)?);
        let (kids, _) = self.secondary_kids(ch, at, n)?;
        self.spawns.extend(kids.into_iter().map(|k| (ch, k)));
        Ok(())
    }

    /// The secondary troops of `src` at (x, y), in its summon pattern. A `count` of 0 is the level's own.
    #[allow(clippy::type_complexity)]
    fn secondary_kids(&mut self, src: Ptr, (x, y): (i32, i32), count: i32) -> R<(Vec<Kid>, Option<(Ptr, u32)>)> {
        let all = datas(self.m.img);
        let combat = crate::object::combat_getter(self, src)?;
        let ld = self.ptr(combat, 0x18, "combat+0x18 data")?;
        let pattern = self.i32(ld, 0x1a8, "data+0x1a8 SummonPattern")?;
        let pdata = self.ptr(src, 0x18, "char+0x18 data")?;
        let secondary = secondary_of(self, pdata, &all)?;
        let a = Args { troop: None, count, level: 0, x, y, pattern, r: -1, team: -1, given: None, avatar: false };
        Ok((self.attempt(|e| check_spawning(e, src, &a, secondary, None))?, secondary))
    }

    /// Merges the owner of `combat` with `t`.
    pub(super) fn plan_merge(&mut self, combat: Ptr, t: Ptr) -> R<()> {
        let all = datas(self.m.img);
        let owner = self.ptr(combat, 8, "combat+0x8 owner")?;
        let kids = self.attempt(|e| crate::merge::merge(e, combat, t, &all))?;
        self.spawns.extend(kids.into_iter().map(|k| (owner, k)));
        Ok(())
    }

    /// Queues the `n` troops released by ability `ab`.
    pub(super) fn plan_release(&mut self, ab: Ptr, n: i32) -> R<()> {
        let owner = self.ptr(ab, 0x38, "ability+0x38 owner")?;
        let kids = self.attempt(|e| ability_spawn(e, ab, n))?;
        self.spawns.extend(kids.into_iter().map(|k| (owner, k)));
        Ok(())
    }

    /// Queues the troops that come out of destroyed building `bld`.
    pub(super) fn plan_crew(&mut self, bld: Ptr) -> R<()> {
        let kids = crate::ammo::death_troops(self, bld, &datas(self.m.img))?;
        if !kids.is_empty() && !self.births && !self.hatch_births {
            return missing("unsupported ammo troops in a run that builds no births");
        }
        self.spawns.extend(kids.into_iter().map(|k| (bld, k)));
        Ok(())
    }

    /// A unit that dies when its summon limit is reached dies once it has summoned that many.
    pub(super) fn summon_limit_port(&mut self, combat: Ptr) -> R<()> {
        let d = self.ptr(combat, 0x18, "combat+0x18 data")?;
        if self.u8(d, 0x18c, "data+0x18c DiesWhenSpawnLimitReached")? == 0 {
            return Ok(());
        }
        let limit = self.i32(d, 0x188, "data+0x188 SummonLifetimeLimit")?;
        if limit > 0 && limit <= self.i32(combat, 0x19c, "combat+0x19c summons")? {
            let owner = self.ptr(combat, 8, "combat+0x8 owner")?;
            let hp = crate::object::hitpoint_getter(self, owner)?;
            if hp != 0 {
                return self.attempt(|e| crate::pierce_victim::lethal_hit(e, hp));
            }
        }
        Ok(())
    }
}

/// Where planned children were born, which decides the ticks they take in their birth sub-step.
#[derive(Clone, Copy, PartialEq)]
pub enum BornIn {
    /// in the 3b combat tick (list 1): the pass's hitpoint tick only (death.rs `newborn_pass`)
    Pass,
    /// by a command before the sub-step, whose lists then hold the child
    Command,
    /// A unit born during the stage. Only one released at the start of the sub-step gets its own update in it.
    Stage,
}

/// Builds the planned children (`spawns`, in plan order) into `img` and gives them the ticks of `when`. An
/// avatar-level child takes its level from `troops` (the attacker's lab levels), a defender from the home avatar's.
/// Returns the built objects.
#[allow(clippy::too_many_arguments)]
pub fn build_spawns(img: &mut Image, spawns: Vec<(Ptr, Kid)>, when: BornIn, overlay: &Overlay, al: &dyn BirthAlloc,
                    troops: &[(u32, i32)], tally: &mut Tally) -> Vec<Ptr> {
    if spawns.is_empty() {
        return Vec::new();
    }
    let mut born = Vec::new();
    for (parent, mut k) in spawns {
        if k.avatar {
            let levels = if k.team == 1 { &overlay.home_troops[..] } else { troops };
            let Some(&(_, lvl)) = levels.iter().find(|t| t.0 == k.gid) else {
                tally.tick(&format!("summon troop: no avatar level of {}", k.gid));
                continue;
            };
            k.lvl = lvl;
        }
        child(img, overlay, al,parent, &k, "summon troop", tally, &mut born);
    }
    match when {
        BornIn::Command | BornIn::Stage => born,
        BornIn::Pass => newborn_pass(img, overlay, born, false, tally),
    }
}

/// Gives characters born early in the sub-step their first update, after all the existing ones. Returns the spells
/// their abilities cast.
pub(super) fn newborn_substep(img: &mut Image, overlay: &Overlay, born: &[Ptr], tally: &mut Tally) -> Vec<HitCast> {
    let mut casts = Vec::new();
    for &ch in born {
        let Some(o) = img.objs.get(&ch).filter(|o| o.pool == CHARACTER && o.bytes.len() >= 0x60) else { continue };
        let (combat, mov) = (word(&o.bytes, 0x40), word(&o.bytes, 0x58));
        let t = img.clone();
        let mut env = BattleEnv::new(Memory::new(img, overlay, data_ctx(img, combat)));
        (env.hp_t, env.t1, env.births, env.hit_casts) = (Some(&t), Some(&t), true, Some(Vec::new()));
        let mut r = if combat == 0 { Ok(()) } else { env.attempt(|c| subtick(c, combat)) };
        env.m.data = None;
        if r.is_ok() && mov != 0 {
            r = env.attempt(|c| move_substep(c, mov).and_then(|()| sync_position(c, ch, mov)));
        }
        // An ability given at birth steps and can activate on the first sub-step.
        if let Err(e) = env.attempt(|c| ability_subtick(c, ch)) {
            tally.tick(&format!("newborn ability sub-tick: {}", e.0));
        }
        let (writes, paths) = (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.laid));
        let cast = env.hit_casts.take().unwrap_or_default();
        drop(env);
        match r {
            Ok(()) => {
                casts.extend(cast);
                // hit words too: a Magic Mirror copy's HealthOverride sets its HP here
                writes.into_iter().for_each(|(a, b)| {
                    img.poke(a & !SHADOW, b);
                });
                lay_paths(img, paths);
            }
            Err(e) => tally.tick(&format!("newborn sub-step: {}", e.0)),
        }
    }
    casts
}

/// Advances the clock of each of a newborn's abilities and runs its update, including activation.
fn ability_subtick(c: &mut BattleEnv, ch: Ptr) -> R<()> {
    let comp = modifier_lookup(c, ch)?;
    if comp == 0 {
        return Ok(());
    }
    for ab in c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")? {
        if ab != 0 && updates(c, ab)? {
            clock_step(c, ab)?;
            update(c, ab)?;
        }
    }
    Ok(())
}

fn word(b: &[u8], o: usize) -> Ptr {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) & ADDR_MASK
}
