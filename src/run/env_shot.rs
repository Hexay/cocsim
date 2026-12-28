//! Creates projectiles, giving each an id, its data and a random seed.
use crate::idle_walk::logic_rand;
use super::env::BattleEnv;
use crate::ability_arrow::ArrowCalls;
use crate::ability_dash::DashCalls;
use crate::bunker::Slot;
use crate::image::{Image, Obj};
use crate::fire_aim::Projectile;
use crate::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use crate::shot::{ShotCalls, shot};
use crate::bounce_queue::{SLOTS, decode};
use crate::preferences::own_addr_gid;
use crate::shot_object::{NEW_BOUNCE_LIST, NEW_HIT_LIST, Proj, RUN_BOUNCE_LISTS, RUN_LISTS, RUN_LIST_ROOM, RUN_LIST_STRIDE, RUN_POINTS, SIZE};

const PROJECTILE: u8 = 1;
const OBJ_MGR: u8 = 33;
/// ObjMgr +0x58 + 4·type: the next id of LogicProjectile (type 2); gid = (500 + 2)·1e6 + id.
const NEXT_ID: usize = 0x60;
const GID_BASE: u32 = 502_000_000;
/// Free-run addresses, above the 48-bit client heap.
const HEAP: u64 = 0x70_0000_0000_0000;
const DEF_BASE: u64 = 0x60_0000_0000_0000;
pub use crate::image::RUN_HEAP;
const DEF_STRIDE: u64 = 0x40;

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

impl ShotCalls for BattleEnv<'_> {
    fn pdata(&mut self, gid: u32, off: u64, what: &str) -> R<i32> {
        match self.m.overlay.data.get(&gid).and_then(|r| r.get(&off)).and_then(|v| v.first()) {
            Some(&v) => Ok(v as i32),
            None => missing(format!("{what} (no overlay column for gid {gid})")),
        }
    }
    fn pdata_ptr(&mut self, gid: u32) -> Ptr {
        self.m.img.defs.head_of(gid).unwrap_or(DEF_BASE + DEF_STRIDE * gid as u64)
    }
    /// The BunkerSlots record (bunker.rs), as an earlier share of this pass left it.
    fn bunker_slots(&mut self, bk: Ptr) -> R<Vec<Slot>> {
        let Some(v) = self.cc_slots.as_ref() else { return missing("unsupported Clan Castle troops carried in shots") };
        match v.iter().rev().find(|e| e.0 == bk) {
            Some(e) => Ok(e.1.clone()),
            None => super::bunker::slots_of(self.m.img, bk)
                .map_or_else(|| missing("no recorded bunker slot record"), Ok),
        }
    }
    fn set_bunker_slots(&mut self, bk: Ptr, slots: Vec<Slot>) -> R<()> {
        let Some(v) = self.cc_slots.as_mut() else { return missing("unsupported Clan Castle troops carried in shots") };
        v.push((bk, slots));
        Ok(())
    }
    fn snap_passable(&mut self, x: i32, y: i32, r: i32) -> R<Option<(i32, i32)>> {
        crate::trap_tick::snap_passable(self, x, y, r)
    }
}

impl ArrowCalls for BattleEnv<'_> {
    fn add_projectile(&mut self, p: Proj) {
        if self.births {
            self.born.push(p.0);
        }
    }
    fn level_clock(&mut self, level: Ptr) -> R<i32> {
        Ok(self.i32(level, 0x60, "level+0x60 sub-step")?.wrapping_sub(self.frame_counted as i32))
    }
    fn ability_pref_class(&mut self, ab: Ptr) -> R<Ptr> {
        let sad = self.ptr(ab, 0x10, "ability+0x10 SpecialAbilityData")?;
        let level = self.i32(ab, 0x58, "ability+0x58 level")?.max(0) as usize;
        super::env_fire::ability_pref_class(&self.m, sad, level)
    }
    fn release_troops(&mut self, ab: Ptr, n: i32) -> R<()> {
        // Shots released by a death blast in the late pass are collected too.
        if self.births || self.hatch_births { self.plan_release(ab, n) } else { Ok(()) }
    }
    fn extra_abilities(&mut self, ab: Ptr, _: Ptr) -> R<()> {
        match self.season.as_mut() {
            Some(made) => Ok(made.push(ab)),
            None => crate::mem::missing("unsupported extra abilities"),
        }
    }
    /// A scan that stops is rolled back alone; the update goes on.
    fn dash_scan(&mut self, ab: Ptr) -> R<()> {
        if let Err(m) = self.attempt(|e| crate::dash_scan::scan(e, ab)) {
            self.fallbacks.push(format!("dash scan skipped ({})", m.0.replace(": ", " - ")));
        }
        Ok(())
    }
    fn cast_spell_target(&mut self, ab: Ptr) -> R<Ptr> {
        crate::cast_target::cast_target(self, ab)
    }
    fn dash(&mut self, ab: Ptr) -> R<()> {
        crate::ability_dash::dash(self, ab)
    }
    /// A Crafting Station's refresh is its setup's (setup/station.rs).
    fn health_override(&mut self, hp: Ptr) -> R<()> {
        match self.season {
            Some(_) => Ok(()),
            None if self.births => crate::ability_projectile::AbilityCalls::ability_health(self, hp),
            None => crate::mem::missing("unsupported ability property=0x3e"),
        }
    }
}

impl DashCalls for BattleEnv<'_> {
    /// The image's combat components (unit pool 12, defense pool 17); the dash's forget is per combat, so order is moot.
    fn village_combats(&mut self) -> R<Vec<Ptr>> {
        Ok(self.m.img.objs.iter().filter(|(_, o)| o.pool == 12 || o.pool == 17).map(|(a, _)| *a).collect())
    }
    /// An untracked candidate list drops the dasher by its team, as a freed object's (env_forget.rs `list_drop`).
    fn dash_forget(&mut self, combat: Ptr, obj: Ptr) -> R<()> {
        let hp = crate::object::hitpoint_getter(self, obj)?;
        let team = self.i32(hp, 0x14, "hitpoint+0x14 team")?;
        let saved = self.freed_teams.clone();
        self.freed_teams.get_or_insert_with(Default::default).insert(obj, team);
        let r = crate::target_forget::forget(self, combat, obj);
        self.freed_teams = saved;
        r
    }
    fn status_clear(&mut self, obj: Ptr) -> R<()> {
        self.slows.push(super::env_slow::SlowAdd::clear(obj, false));
        Ok(())
    }
}

/// TickCalls::shot: a shot that stops is skipped alone (fire keeps its combat words).
pub(super) fn shot_hook(e: &mut BattleEnv, combat: Ptr, t: Ptr, p: Projectile, k: i32, n: i32) -> R<()> {
    if !e.births {
        return Ok(());
    }
    match e.attempt(|e| shot(e, combat, t, p, k, n)) {
        Ok(pr) => e.born.push(pr.0),
        Err(m) => e.fallbacks.push(format!("zone projectile skipped: {}", m.0)),
    }
    Ok(())
}

/// Writes the header of a data object that has not been loaded yet.
pub(super) fn add_head(img: &mut Image, def: Ptr) {
    if img.defs.contains_key(&def) {
        return;
    }
    let gid = if (DEF_BASE..HEAP).contains(&def) { Some(((def - DEF_BASE) / DEF_STRIDE) as u32) } else { own_addr_gid(def) };
    if let Some(gid) = gid {
        let mut head = vec![0u8; 0x40];
        head[0x18..0x1c].copy_from_slice(&gid.to_le_bytes());
        img.defs.insert(def, head);
    }
}

/// The GlobalID the next projectile gets.
pub(super) fn next_gid(img: &Image) -> u32 {
    let mgr = img.objs.of_pool(OBJ_MGR).find(|(_, o)| o.bytes.len() >= NEXT_ID + 4);
    GID_BASE.wrapping_add(mgr.map_or(0, |(_, o)|u32_at(&o.bytes, NEXT_ID)))
}

/// Adds the new projectiles. Bytes past the fixed record size are the targets each has already hit.
pub fn add_births(img: &mut Image, born: Vec<Vec<u8>>) {
    for mut b in born {
        let hit: Vec<Ptr> = b.split_off(SIZE.min(b.len())).chunks_exact(8)
            .map(|p| u64::from_le_bytes(p.try_into().unwrap())).collect();
        let mgr = img.objs.of_pool(OBJ_MGR).find(|(_, o)| o.bytes.len() >= NEXT_ID + 4).map(|(a, _)| *a);
        let id = match mgr {
            Some(a) => {
                let id = u32_at(&img.objs[&a].bytes, NEXT_ID);
                img.set_i32(a + NEXT_ID as u64, id.wrapping_add(1) as i32);
                id
            }
            None => img.objs.values().filter(|o| o.pool == PROJECTILE && o.bytes.len() >= 0x34)
                .map(|o| u32_at(&o.bytes, 0x30).wrapping_sub(GID_BASE).wrapping_add(1)).max().unwrap_or(0),
        };
        let gid = GID_BASE.wrapping_add(id);
        b[0x30..0x34].copy_from_slice(&gid.to_le_bytes());
        if let Some(s) = object_seed(img, u64::from_le_bytes(b[8..16].try_into().unwrap()), gid) {
            b[0x114..0x118].copy_from_slice(&s.to_le_bytes());
        }
        // the ProjectileData (+0x18) and HitSpell SpellData (+0x1a0) heads
        for off in [0x18, 0x1a0] {
            add_head(img, u64::from_le_bytes(b[off..off + 8].try_into().unwrap()));
        }
        if u64::from_le_bytes(b[0x290..0x298].try_into().unwrap()) == NEW_HIT_LIST {
            let list = add_hit_list(img, gid, &hit);
            b[0x290..0x298].copy_from_slice(&list.to_le_bytes());
        }
        if u64::from_le_bytes(b[0x258..0x260].try_into().unwrap()) == NEW_BOUNCE_LIST {
            let list = add_run_list(img, RUN_BOUNCE_LISTS, gid, &[]);
            b[0x258..0x260].copy_from_slice(&list.to_le_bytes());
        }
        for (i, s) in SLOTS.into_iter().enumerate() {
            if let Some((x, y)) = decode(u64::from_le_bytes(b[s..s + 8].try_into().unwrap())) {
                let at = RUN_POINTS + 0x20 * gid as u64 + 8 * i as u64;
                add_point(img, at, (x, y));
                b[s..s + 8].copy_from_slice(&at.to_le_bytes());
            }
        }
        img.objs.insert(HEAP + 0x300 * gid as u64, Obj { pool: PROJECTILE, bytes: b });
    }
}

/// A projectile's random seed, derived from the game mode seed and the object id. None when the game mode value is
/// missing.
fn object_seed(img: &Image, level: Ptr, gid: u32) -> Option<u32> {
    let word = |a: u64, n: usize| img.holding(a).and_then(|(base, _, b)| {
        let o = ((a & ADDR_MASK) - base) as usize;
        b.get(o..o + n).map(|w| w.iter().rev().fold(0u64, |v, &x| v << 8 | x as u64))
    });
    let gm = word(level.wrapping_add(0x58), 8)?;
    let mut s = (word(gm.wrapping_add(0x70), 4)? as u32).wrapping_add(gid);
    let mut r = 0;
    for _ in 0..4 {
        r = logic_rand(&mut s, 0x7fff_ffff);
    }
    Some(r as u32)
}

/// An 8-byte bounce-queue point (x, y) at `at` (bounce_queue.rs).
pub fn add_point(img: &mut Image, at: Ptr, p: (i32, i32)) {
    let mut bytes = p.0.to_le_bytes().to_vec();
    bytes.extend_from_slice(&p.1.to_le_bytes());
    img.objs.insert(at, Obj { pool: RUN_HEAP, bytes });
}

/// A run hit-once list for projectile `gid` holding `members` (capacity 8, or the next power-of-two grow that
/// holds them); returns its address.
pub fn add_hit_list(img: &mut Image, gid: u32, members: &[Ptr]) -> Ptr {
    add_run_list(img, RUN_LISTS, gid, members)
}

/// `add_hit_list` in the list range at `base` (hit-once or bounced-to lists).
pub fn add_run_list(img: &mut Image, base: Ptr, gid: u32, members: &[Ptr]) -> Ptr {
    let list = base + RUN_LIST_STRIDE * gid as u64;
    let n = members.len().min(RUN_LIST_ROOM as usize);
    let mut cap = 8;
    while cap < n {
        cap *= 2;
    }
    let mut head = vec![0u8; 0x10];
    head[0..8].copy_from_slice(&(list + 0x10).to_le_bytes());
    head[8..12].copy_from_slice(&(cap as u32).to_le_bytes());
    head[12..16].copy_from_slice(&(n as u32).to_le_bytes());
    let mut data = vec![0u8; 8 * RUN_LIST_ROOM as usize];
    for (i, m) in members[..n].iter().enumerate() {
        data[8 * i..8 * i + 8].copy_from_slice(&m.to_le_bytes());
    }
    img.objs.insert(list, Obj { pool: RUN_HEAP, bytes: head });
    img.objs.insert(list + 0x10, Obj { pool: RUN_HEAP, bytes: data });
    list
}
