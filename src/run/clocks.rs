//! Advances the simulation's clocks each sub-step: ability clocks, level frame counters and the object and trigger
//! clocks.
use super::env::BattleEnv;
use super::own::{self, Field};
use super::pass::{Entry, Step};
use super::pass_order::{entries, rows};
use super::sub::stage;
use super::tally::{Tally, bytes};
use crate::clocks::{ability_clocks, building_clocks, building_idle, character_clocks, level_frame_clocks};
use crate::mem::{ADDR_MASK, Ptr, R};
use crate::aura_carry::{carry_aura_slots, carry_gear_auras};
use crate::char_state::no_clip_tick;
use crate::reveal::{reveal_tick, shown};
use crate::seasonal::updates_of;
use crate::turret_slew::turret_slew;
use crate::image::Image;
use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use std::sync::Arc;

#[derive(Default)]
pub struct ClockLists {
    /// ability owner → its abilities (for the +0xca seed)
    by_owner: Arc<HashMap<Ptr, Vec<Ptr>>>,
    pub levels: Vec<Entry>,
    pub buildings: Vec<Entry>,
    pub chars: Vec<Entry>,
}

impl ClockLists {
    /// The buildings that own an ability.
    pub fn able_buildings(&self) -> impl Iterator<Item = &Entry> {
        self.buildings.iter().filter(|e| self.by_owner.contains_key(&e.owner))
    }
}

fn word(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) & ADDR_MASK
}

fn gid(b: &[u8]) -> u32 {
    b.get(0x30..0x34).map_or(0, |w| u32::from_le_bytes(w.try_into().unwrap()))
}

fn pool(img: &Image, p: u8, min_len: usize, owner_off: Option<usize>) -> Vec<Entry> {
    let mut v: Vec<Entry> = img.objs.of_pool(p).filter(|(_, o)| o.bytes.len() >= min_len).map(|(a, o)| {
        let owner = owner_off.map_or(*a, |off| word(&o.bytes, off));
        let g = img.objs.get(&owner).map_or(0, |x| gid(&x.bytes));
        Entry { combat: *a, owner, pool: p, gid: g }
    }).collect();
    v.sort_by_key(|e| (e.gid, e.combat));
    v
}

fn buildings(img: &Image) -> Vec<Entry> {
    entries(img.units().buildings.get_or_init(|| rows(pool(img, 3, 0x1a4, None))))
}

fn chars(img: &Image) -> Vec<Entry> {
    entries(img.units().chars.get_or_init(|| rows(pool(img, 0, 0x1d0, None))))
}

fn abilities_of(img: &Image) -> Arc<HashMap<Ptr, Vec<Ptr>>> {
    img.units().abilities.get_or_init(|| {
        let mut by_owner: HashMap<Ptr, Vec<Ptr>> = HashMap::default();
        for e in pool(img, 38, 0xf8, Some(0x38)) {
            by_owner.entry(e.owner).or_default().push(e.combat);
        }
        Arc::new(by_owner)
    }).clone()
}

pub fn lists(img: &Image) -> ClockLists {
    ClockLists { by_owner: abilities_of(img), levels: pool(img, 28, 0x24c, None), buildings: buildings(img), chars: chars(img) }
}

/// Ability clocks of one owner, reading each active flag as it was before this sub-step's ability update.
pub fn abilities(env: &mut BattleEnv, s: &Step, tally: &mut Tally, ran: &mut HashSet<Ptr>, l: &ClockLists, owner: Ptr) {
    let Some(abs) = l.by_owner.get(&owner) else { return };
    let seeded: Vec<u64> = abs.iter().map(|a| a + 0xca).filter(|a| !env.m.writes.contains(*a)).collect();
    for a in &seeded {
        if let Some(v) = bytes(s.img_t, *a, 1) {
            env.m.writes.insert(*a, v[0]);
        }
    }
    let e = Entry { combat: owner, owner, pool: 38, gid: 0 };
    let unown: Vec<(Ptr, &'static [Field])> = abs.iter().map(|a| (*a, own::ABILITY_CLOCK_FIELDS)).collect();
    let mut stepped = HashSet::default();
    stage(env, tally, &mut stepped, &e, "ability clocks", &unown, |c| ability_clocks(c, owner));
    for a in &seeded {
        env.m.writes.remove(*a);
    }
    if !stepped.is_empty() {
        ran.extend(abs);
    }
}

/// Updates a building's abilities after their clocks, which activates the Crafting Station's.
pub fn ability_updates(env: &mut BattleEnv, tally: &mut Tally, ran: &mut HashSet<Ptr>, l: &ClockLists,
                       owner: Ptr) {
    if l.by_owner.contains_key(&owner) {
        let e = Entry { combat: owner, owner, pool: 38, gid: 0 };
        stage(env, tally, ran, &e, "ability updates", &[], |c| updates_of(c, owner));
    }
}

pub fn auras(env: &mut BattleEnv, s: &Step, tally: &mut Tally, ran: &mut HashSet<Ptr>, owner: Ptr) {
    if !s.t1.objs.contains_key(&owner) {
        return;
    }
    let e = Entry { combat: owner, owner, pool: 0, gid: 0 };
    stage(env, tally, ran, &e, "carried auras", &[], |c| carry_aura_slots(c, owner));
    stage(env, tally, ran, &e, "carried gear auras", &[], |c| carry_gear_auras(c, owner));
}

pub fn slew(env: &mut BattleEnv, s: &Step, tally: &mut Tally, ran: &mut HashSet<Ptr>, e: &Entry) {
    if e.pool == 3 && s.t1.objs.contains_key(&e.owner) {
        let b = Entry { combat: e.owner, ..*e };
        stage(env, tally, ran, &b, "turret slew", &[(b.combat, own::SLEW_FIELDS)], |c| turret_slew(c, b.combat));
    }
}

/// Level counters.
pub fn rest(env: &mut BattleEnv, tally: &mut Tally, ran: &mut HashSet<Ptr>, l: &ClockLists) {
    for e in &l.levels {
        stage(env, tally, ran, e, "level frame clocks", &[(e.combat, own::LEVEL_FIELDS)], |c| level_frame_clocks(c, e.combat));
    }
}

/// Ticks every building, calling `seen(env, 0)` after each.
pub fn structure_ticks(env: &mut BattleEnv, s: &Step, tally: &mut Tally, ran: &mut HashSet<Ptr>, l: &ClockLists,
                       seen: &mut dyn FnMut(&mut BattleEnv, Ptr)) {
    each(env, s, tally, ran, &l.buildings, "building clocks", own::BUILDING_CLOCK_FIELDS, seen, false, |c, p| building_idle(c, p), |c, p| building_clocks(c, p));
    each(env, s, tally, ran, &l.buildings, "building reveal tick", own::BUILDING_CLOCK_FIELDS, seen, false, |c, p| shown(c, p), |c, p| reveal_tick(c, p));
}

/// The later lists of `object_ticks`, calling `seen(env, object)` before each character tick and with 0 after every tick.
pub fn character_ticks(env: &mut BattleEnv, s: &Step, tally: &mut Tally, ran: &mut HashSet<Ptr>, l: &ClockLists,
                       seen: &mut dyn FnMut(&mut BattleEnv, Ptr)) {
    each(env, s, tally, ran, &l.chars, "character tick", own::CHAR_CLOCK_FIELDS, seen, true, |_, _| false, |c, p| {
        character_clocks(c, p)?;
        no_clip_tick(c, p)
    });
}

#[allow(clippy::too_many_arguments)]
fn each(env: &mut BattleEnv, s: &Step, tally: &mut Tally, ran: &mut HashSet<Ptr>, list: &[Entry], tag: &'static str,
        t: &'static [Field], seen: &mut dyn FnMut(&mut BattleEnv, Ptr), chars: bool,
        idle: impl Fn(&BattleEnv, Ptr) -> bool, f: impl Fn(&mut BattleEnv, Ptr) -> R<()>) {
    // an object freed in this sample has no t + 1 words to run on
    for e in list.iter().filter(|e| s.t1.objs.contains_key(&e.combat)) {
        if chars {
            seen(env, e.combat);
        }
        if !idle(env, e.combat) {
            stage(env, tally, ran, e, tag, &[(e.combat, t)], |c| f(c, e.combat));
        }
        seen(env, 0);
    }
}
