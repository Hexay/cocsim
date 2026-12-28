//! Gives hits their own copy of hitpoint fields, so each hit sees the earlier ones while everything else sees the
//! values for the end of the step.
use super::env::BattleEnv;
use super::env_slow::{SlowAdd, hp_list, live_max};
use super::own;
use super::pass::Entry;
use super::sub::by_gid;
use super::tally::bytes;
use crate::image::Image;
use crate::area_hit::AreaCalls;
use crate::grid::Since;
use crate::forced_drop::forced_drop;
use crate::hit::HitCalls;
use crate::mem::{Mem, Ptr, R, missing};
use crate::object::{combat_getter, hitpoint_getter};
use crate::step::{COOL, TARGET};
use crate::target_tests::is_wall;
use crate::writes::Writes;

pub const SHADOW: u64 = 1 << 62;

impl HitCalls for BattleEnv<'_> {
    fn revive(&mut self, hero: Ptr, pct: i32) -> R<()> {
        crate::spell_target::rise(self, hero, pct)
    }
    fn release_damaged(&mut self, ch: Ptr, n: i32) -> R<()> {
        self.plan_damaged(ch, n)
    }

    fn hp_read(&mut self, hp: Ptr, off: u64, n: usize, what: &str) -> R<u64> {
        let a = (hp + off) | SHADOW;
        if self.m.writes.contains(a) {
            return self.m.read(a, n, what);
        }
        // An object born in this step has only its current words.
        let Some(b) = self.hp_t.and_then(|t| bytes(t, hp + off, n as u64)).or_else(|| bytes(self.m.img, hp + off, n as u64)) else {
            return missing(format!("{what} (hitpoint word at t)"));
        };
        Ok(b.iter().rev().fold(0u64, |v, &x| v << 8 | x as u64))
    }
    fn hp_write(&mut self, hp: Ptr, off: u64, n: usize, v: u64, what: &str) -> R<()> {
        self.write((hp + off) | SHADOW, n, v, what)
    }
    /// Served per HeroData GlobalID; the served item count must be the character's +0x20c.
    fn gear_dps(&mut self, owner: Ptr) -> R<Vec<i32>> {
        let data = self.ptr(owner, 0x18, "char+0x18 data")?;
        let gid = self.i32(data, 0x18, "data+0x18 GlobalID")? as u32;
        let n = self.i32(owner, 0x20c, "char+0x20c equipment count")?;
        match self.m.overlay.hero_gear.get(&gid) {
            Some(d) if d.len() as i32 == n => Ok(d.clone()),
            _ => missing(format!("hero equipment of {gid} (char +0x200 not recorded, none available for {n} items)")),
        }
    }
    fn gear_heal(&mut self, owner: Ptr, ability: Ptr) -> R<i32> {
        let n = self.i32(owner, 0x20c, "char+0x20c equipment count")?;
        if n < 1 {
            return Ok(0);
        }
        let data = self.ptr(owner, 0x18, "char+0x18 data")?;
        let gid = self.i32(data, 0x18, "data+0x18 GlobalID")? as u32;
        let ab = self.i32(ability, 0x18, "SpecialAbilityData+0x18 GlobalID")? as u32;
        match self.m.overlay.hero_gear_heal.get(&gid) {
            Some(d) if d.len() as i32 == n => Ok(d.iter().filter(|(g, _)| *g == ab).map(|(_, h)| h).sum()),
            _ => missing(format!("hero equipment heal of {gid} (char +0x200 not recorded, none available for {n} items)")),
        }
    }
    fn reduction_max(&mut self, hp: Ptr) -> R<i32> {
        match hp_list(self.m.img, hp) {
            Some(r) => Ok(live_max(&r.bytes)),
            None => missing("unsupported hp+0x68 reduction list (arrays not recorded, no run record)"),
        }
    }
    fn reduction_queued(&self, hp: Ptr) -> i32 {
        let own = self.slows.iter().filter(|a| self.births && a.hp && a.obj == hp && a.delay < 1);
        own.map(|a| a.pct).fold(0, i32::max)
    }
    /// Every character whose combat +0x498 names `master`, by address (hero_save.rs).
    fn master_pets(&mut self, master: Ptr) -> R<Vec<Ptr>> {
        let mut out = Vec::new();
        for ch in self.area_objects(true)? {
            let combat = combat_getter(self, ch)?;
            if combat != 0 && self.ptr(combat, 0x498, "combat+0x498 master")? == master {
                out.push(ch);
            }
        }
        Ok(out)
    }
    /// The victim's hitpoints are pinned first so the activation does not see it as already dead.
    fn death_input(&mut self, ability: Ptr) -> R<bool> {
        let hp = self.ptr(ability, 0x48, "ability+0x48 hitpoint")?;
        let cur = self.hp_read(hp, 0x20, 4, "hp+0x20 hp")?;
        self.hp_write(hp, 0x20, 4, cur, "no hp+0x20 hp word (pinned hit)")?;
        self.attempt(|e| crate::death_input::simulated_input(e, ability))
    }
    fn abilities_reflect(&mut self, mods: Ptr, attacker: Ptr, damage: i32) -> R<()> {
        self.attempt(|e| crate::reflect::abilities_reflect(e, mods, attacker, damage))
    }
    fn reflect_answer(&mut self, combat: Ptr, attacker: Ptr, damage: i32) -> R<()> {
        self.attempt(|e| crate::reflect_spike::answer(e, combat, attacker, damage))
    }
    fn ability_update(&mut self, ab: Ptr) -> R<()> {
        self.attempt(|e| crate::ability_update::update(e, ab))
    }
    /// True when the attacker's `TriggerHeroAbilityOnDeath` setting is on, which is also the default when no settings
    /// are available.
    fn auto_hero_abilities(&mut self, level: Ptr) -> R<bool> {
        match self.attempt(|e| crate::death_input::auto_hero_abilities(e, level)) {
            Ok(on) => Ok(on),
            Err(_) => {
                self.fallbacks.push("Auto Use Hero Abilities <- on (no attacker variables list)".into());
                Ok(true)
            }
        }
    }
    /// What happens when a unit or building dies, such as death abilities, death spawns, death blasts and the
    /// destruction count.
    fn death(&mut self, hp: Ptr) -> R<()> {
        use crate::character_death as cd;
        let owner = self.ptr(hp, 8, "hp+0x8 owner")?;
        let pure = self.births || self.hatch_births || self.free_run;
        if !pure {
            self.fallbacks.push("death <- t + 1 (owner vt+0x28)".into());
        }
        let kind = self.get_type(owner)?;
        if kind == 1 {
            self.kills.push(owner);
            use crate::ability_on_death::{friendly_death, own_abilities}; // a failure here leaves the hit itself in place
            if let Err(m) = self.attempt(|e| own_abilities(e, owner)) {
                self.fallbacks.push(format!("abilities on death skipped ({})", m.0.replace(": ", " - ")));
            }
            // a pure run's 3c (hatch_births) too: a hero a death blast kills (run_object_ticks takes its slows)
            if (self.births || self.hatch_births) && crate::target_tests::is_hero(self, owner)? {
                self.attempt(|e| crate::hero_death::hero_death(e, owner, hp))?;
                self.slows.extend([SlowAdd::clear(owner, false), SlowAdd::clear(hp, true)]);
            }
            if pure {
                self.part("carried master", |e| cd::carried_master_drop(e, owner));
                // The tombstone is cosmetic and is not simulated (see `tombstone_due`).
            }
            if let Err(m) = self.attempt(|e| friendly_death(e, owner)) {
                self.fallbacks.push(format!("friendly death skipped ({})", m.0.replace(": ", " - ")));
            }
            if self.births {
                crate::dead_removal::timed_hero_death(self, owner)?;
            }
            if pure {
                self.part("revive clock", |e| cd::revive_clock(e, owner));
            }
        } else if kind == 0 && pure {
            self.part("Town Hall destroyed", |e| cd::town_hall_destroyed(e, owner));
            self.part("ammo as troops", |e| e.plan_crew(owner));
        }
        let level = self.ptr(owner, 8, "obj+0x8 level")?;
        self.recount(level);
        if is_wall(self, owner)? {
            wall_listeners(self)?;
        }
        Ok(())
    }
}

/// A builder returning to a destroyed hut dies on arrival, whatever its hitpoints.
pub fn builder_home(env: &mut BattleEnv, combat: Ptr) -> R<()> {
    env.attempt(|e| {
        let owner = e.ptr(combat, 8, "combat+0x8 owner")?;
        let hp = hitpoint_getter(e, owner)?;
        e.set_hp_i32(hp, 0x20, 0, "no hp+0x20 hp word (builder home)")?;
        HitCalls::death(e, hp)
    })
}

/// A destroyed wall makes units targeting it drop the target. This depends on the retarget-after-wall setting and on
/// whether the unit is attacking.
fn wall_listeners(c: &mut BattleEnv) -> R<()> {
    let retarget = c.global_u8(0x5a8)? != 0;
    for ch in c.area_objects(true)? {
        let combat = combat_getter(c, ch)?;
        if combat == 0 {
            continue;
        }
        let t = c.ptr(combat, TARGET, "combat+0x28 target")?;
        if t == 0 || !is_wall(c, t)? {
            continue;
        }
        let thp = c.ptr(t, 0x48, "obj+0x48 hitpoint")?;
        let alive = thp == 0 || c.hp_i32(thp, 0x20, "hp+0x20 hp")? > 0;
        let wall = if !alive {
            if !retarget && c.u8(combat, 0x2a1, "combat+0x2a1 wall drop")? == 0 {
                continue;
            }
            false
        } else if c.u8(combat, 0x280, "combat+0x280 attacked")? == 0 && c.i32(combat, COOL, "combat+0x140 cool")? < 1 {
            false
        } else {
            c.i32(combat, 0x478, "combat+0x478 activation delay")? < 1
        };
        forced_drop(c, combat, -1, wall, false)?;
    }
    Ok(())
}

/// Area effects visit objects in order of id, which is the order they were added.
impl AreaCalls for BattleEnv<'_> {
    fn area_objects(&mut self, chars_only: bool) -> R<Vec<Ptr>> {
        let mut out = if chars_only { Vec::new() } else { by_gid(self.m.img, 3, 0x60) };
        out.extend(by_gid(self.m.img, 0, 0x60));
        Ok(out.into_iter().map(|e| e.owner).collect())
    }

    /// The characters only the image before the pass (`hp_t`) or only this one holds.
    fn grid_since(&mut self) -> R<Since> {
        let Some(before) = self.hp_t.filter(|_| self.births && !self.grid_stale) else {
            return Ok(Since { stale: self.grid_stale, ..Since::default() });
        };
        let (now, old) = (self.m.img, by_gid(before, 0, 0x60));
        let at = |e: &Entry, off| bytes(before, e.owner + off, 4).map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()));
        let gone = old.iter().filter(|e| !now.objs.contains_key(&e.owner))
            .map(|e| (e.gid as i32, (at(e, 0x20), at(e, 0x24)))).collect();
        let born = by_gid(now, 0, 0x60).into_iter().map(|e| e.owner).filter(|a| !before.objs.contains_key(a)).collect();
        Ok(Since { stale: false, gone, born })
    }

    /// Slows added here are not visible to readers of the current status list.
    fn slow_add(&mut self, obj: Ptr, pct: i32, ticks: i32, delay: i32) -> R<()> {
        if self.run_lists() && self.ptr(obj, 0x108, "obj+0x108 status")? == 0 {
            self.write(obj + 0x108, 8, obj | 4, "obj+0x108 status")?;
        }
        self.slows.push(SlowAdd { obj, pct, ticks, delay, hp: false, clear: false });
        Ok(())
    }
    /// The hp+0x68 list is the run's own record (env_slow.rs `apply_slows`).
    fn shield_add(&mut self, hp: Ptr, pct: i32, ticks: i32) -> R<()> {
        self.slows.push(SlowAdd { obj: hp, pct, ticks, delay: 0, hp: true, clear: false });
        Ok(())
    }
}

fn same_hit_words(a: &Image, b: &Image, hp: Ptr) -> bool {
    let (Some(a), Some(b)) = (a.objs.get(&hp), b.objs.get(&hp)) else { return false };
    own::HIT_FIELDS.iter().map(|f| f.off as usize..(f.off + f.size * f.count) as usize)
        .all(|r| a.bytes.get(r.clone()) == b.bytes.get(r))
}

/// Writes the hit-owned fields of every hitpoint component: the values from this step's hits, else the old ones.
pub fn apply_hits(img: &mut Image, img_t: &Image, hps: &[Entry], heap: &Writes) {
    let offs = own::owned_bytes_of(own::HIT_FIELDS);
    for e in hps {
        if !heap.any_in(e.combat | SHADOW, offs[offs.len() - 1] + 1) {
            if !same_hit_words(img, img_t, e.combat) {
                super::pass::copy_bytes(img, img_t, e.combat, &offs);
            }
            continue;
        }
        for &off in &offs {
            let a = e.combat + off;
            match heap.get(a | SHADOW) {
                Some(b) => {
                    img.poke(a, b);
                }
                None => super::pass::copy_byte(img, img_t, a),
            }
        }
    }
}
