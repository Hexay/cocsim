//! Builds a home village building from its base JSON entry and adds it to the battle.
use super::level::Lv;
use super::{Setup, upgrade};
use crate::char_ctor::{Born, add_component, base_ctor, combat_base, component, hitpoint_ctor, w32, w64, w8};
use crate::hut_defenders::defenders;
use crate::mem::{Mem, Ptr, R};
use crate::mini_level;
use crate::troop_place::place_combat;
use serde_json::Value;

pub const BUILDING: u8 = 3;
const COMBAT: u8 = 17;
const HITPOINT: u8 = 18;
const LAYOUT: u8 = 19;
const VT_BUILDING: u64 = 0x188a7c8;
const VT_LAYOUT: u64 = 0x188cb20;
/// Overlay offset of the per-level building data arrays.
pub const BLD_LEVEL: u64 = 0x10800;
/// component type ids (vt+0x28 of each ctor's vtable), slot owner +0x38 + 8·type
const T_UNIT_STORAGE: u64 = 0;
pub(super) const T_COMBAT: u64 = 1;
const T_HITPOINT: u64 = 2;
pub(super) const T_PRODUCTION: u64 = 3;
pub(super) const T_RESOURCE: u64 = 5;
const T_STORAGE: u64 = 6;
const T_BUNKER: u64 = 7;
pub(super) const T_UNIT_UPGRADE: u64 = 9;
const T_HERO_BARRACK: u64 = 10;
const T_ALLIANCE_STORAGE: u64 = 11;
const T_LAYOUT: u64 = 13;
pub(super) const T_ARMY_SLOT: u64 = 15;
const T_DEFENDERS: u64 = 16; // state is kept in `run/hut.rs`
const T_PARTS: u64 = 18;
pub(super) const T_ABILITY: u64 = 19;
const T_WEAPON: u64 = 17;
const T_HERO_TAVERN: u64 = 21;
const T_SEASONAL: u64 = 22;
/// Set when any level of the building stores a resource.
const DEF_STORAGE: u64 = 0x2f8_0000;

fn blevel(c: &mut impl Mem, data: Ptr, off: u64, lvl: i32, what: &str) -> R<i64> {
    c.level_word(data, BLD_LEVEL + off, lvl, what)
}

fn bdata(c: &mut impl Mem, data: Ptr, off: u64, what: &str) -> R<i64> {
    c.def_word(data, off, what)
}

/// One JSON building ({"data", "id", "lvl", "x", "y", …}).
pub fn load_building(s: &mut Setup, lv: &Lv, j: &Value) {
    let num = |k: &str| j[k].as_i64().unwrap_or(0) as i32;
    let (gid, id) = (num("data") as u32, num("id") as u32);
    let Some(data) = s.def(gid) else {
        *s.stops.entry(format!("building {gid}: no data head")).or_default() += 1;
        return;
    };
    let Some(bld) = s.make(s.alloc.object(BUILDING, id), BUILDING) else {
        *s.stops.entry("building: no allocator answer".into()).or_default() += 1;
        return;
    };
    let child = |s: &mut Setup, off: u64, pool: u8| {
        let at = s.alloc.child(bld, off, pool);
        s.make(at, pool).unwrap_or(0)
    };
    let (combat, hp, layout) = (child(s, 0x40, COMBAT), child(s, 0x48, HITPOINT), child(s, 0xa0, LAYOUT));
    let mut fixed = s.statics.slots(&s.img, s.overlay, gid, combat, 0);
    if !fixed.is_empty() {
        // a weapon keeps its own copy of the item
        fixed.push((bld + 0x180, super::statics::item_at(bld)));
        s.alloc.fix(fixed);
    }
    let heap10 = s.alloc.heap(bld + 0x10).unwrap_or(0) & crate::mem::ADDR_MASK;
    let b = Born { ch: bld, combat, hp, mov: 0, heap10, delta: s.statics.delta(), dump: s.alloc.words() };
    if !s.stage("building ctor", |c| ctor(c, &b, data, lv.level, layout)) {
        return;
    }
    if !s.stage("building load", |c| load(c, &b, data, j)) {
        return;
    }
    // ahead of combat_init, which does not read its words: the overlay serves a weapon mode by the building's id
    s.stage("addGameObject", |c| add_loaded(c, bld, lv.mgr, id, BUILDING_NEXT_ID));
    // its own stage: the AttackerItemData words resolve through the owner's stored level (memory.rs)
    let has = s.img.objs.get(&bld).is_some_and(|o| o.bytes[0x40..0x48].iter().any(|&x| x != 0));
    if has && s.stage("combat_init", |c| place_combat(c, &b)) {
        s.stage("combat load", |c| super::combat_load::combat_load(c, combat, j));
    }
    s.stage("combat enable", |c| upgrade::combat_off(c, &b));
    super::castle::load_bunker(s, &b, data, num("lvl").max(0), j);
}

/// Constructs a building with its hitpoints and layout. A building with an unsupported component is not built.
fn ctor(c: &mut impl Mem, b: &Born, data: Ptr, level: Ptr, layout: Ptr) -> R<()> {
    let bld = b.ch;
    base_ctor(c, b, data, level)?;
    w64(c, bld, b.vt(VT_BUILDING))?;
    w32(c, bld + 0x174, 0x0101_0000)?;
    w32(c, bld + 0x170, 0x100)?;
    w32(c, bld + 0x1a8, -1)?;
    w32(c, bld + 0x22c, -1)?;
    w32(c, bld + 0x1e0, 0x3f80_0000)?;
    w32(c, bld + 0x208, 0x3f80_0000)?;
    let b11d = bdata(c, data, 0x11d, "BuildingData +0x11d")?;
    w8(c, bld + 0x166, b11d as u8)?;
    let hp0 = blevel(c, data, 0x2f0, 0, "BuildingData +0x2f0 Hitpoints[0]")? as i32;
    if hp0 > 0 {
        hitpoint_ctor(c, b, hp0)?;
        w32(c, b.hp + 0x14, 1)?;
        let regen = blevel(c, data, 0x320, 0, "BuildingData +0x320 RegenTime[0]")? as i32;
        w32(c, b.hp + 0x24, regen)?;
        add_component(c, bld, b.hp, T_HITPOINT)?;
    }
    let flag = |c: &mut _, off: u64, what: &str| bdata(c, data, off, what).map(|v| v != 0);
    let seasonal = flag(c, 0x121, "BuildingData +0x121 SeasonalDefense")?;
    let parts = flag(c, 0x550, "BuildingData +0x550 PartsLayout")?;
    other(c, b, T_PARTS, parts.then_some(true))?;
    // An unsupported component that no war base uses.
    let hero = flag(c, 0x390, "BuildingData +0x390 HeroType")? && flag(c, 0x131, "+0x131 IsHeroBarrack")?;
    other(c, b, T_HERO_BARRACK, hero.then_some(true))?;
    let tavern = flag(c, 0x120, "+0x120 HeroTavern")?;
    other(c, b, T_HERO_TAVERN, tavern.then_some(true))?;
    let upgrades = flag(c, 0x123, "+0x123 UNIT")? || flag(c, 0x124, "+0x124 PET")?;
    other(c, b, T_UNIT_UPGRADE, upgrades.then_some(false))?;
    let slot = bdata(c, data, 0x114, "+0x114 ArmySlotType")? != 0;
    other(c, b, T_ARMY_SLOT, slot.then_some(false))?;
    let prod = blevel(c, data, 0x360, 0, "+0x360 UnitProduction[0]")? > 0;
    other(c, b, T_PRODUCTION, prod.then_some(false))?;
    let bunker = flag(c, 0x11e, "BuildingData +0x11e Bunker")?;
    if housing(c, data, 0)? {
        other(c, b, if bunker { T_BUNKER } else { T_UNIT_STORAGE }, Some(true))?;
    }
    if has_combat(c, data, 0, seasonal)? {
        let reflects = c.level_word(data, 0x24e, 0, "AttackerItemData[0] +0x24e ReflectsDamage")? != 0;
        make_combat(c, b, seasonal || reflects)?;
    }
    let resource = flag(c, 0x1f0, "+0x1f0 ProducesResource")?;
    other(c, b, T_RESOURCE, resource.then_some(false))?;
    if bdata(c, data, DEF_STORAGE, "no BuildingData storage word")? != 0 {
        other(c, b, if bunker { T_ALLIANCE_STORAGE } else { T_STORAGE }, Some(true))?;
    }
    component(c, layout, b.vt(VT_LAYOUT), bld)?;
    add_component(c, bld, layout, T_LAYOUT)?;
    if seasonal {
        other(c, b, T_ABILITY, Some(true))?;
        other(c, b, T_SEASONAL, Some(true))?;
    }
    hide(c, b, data, level)
}

/// A Hidden building starts the battle hidden, with a trigger filter.
fn hide(c: &mut impl Mem, b: &Born, data: Ptr, level: Ptr) -> R<()> {
    if bdata(c, data, 0x11c, "BuildingData +0x11c Hidden")? == 0 || !crate::hit::in_battle(c, level)? {
        return Ok(());
    }
    w8(c, b.ch + 0x167, 1)?;
    w8(c, b.ch + 0x171, 1)?;
    w64(c, b.ch + 0x148, b.addr(b.ch + 0x148)?)
}

fn make_combat(c: &mut impl Mem, b: &Born, on: bool) -> R<()> {
    combat_base(c, b)?;
    add_component(c, b.ch, b.combat, T_COMBAT)?;
    enable(c, b, b.combat, T_COMBAT, on)
}

/// Whether the building has a combat component: it deals damage, reflects it, casts a spell or is a seasonal defense.
fn has_combat(c: &mut impl Mem, data: Ptr, lvl: i32, seasonal: bool) -> R<bool> {
    for (off, what) in [(0x24, "Damage"), (0x138, "Damage2"), (0x128, "ShockwavePushStrength"),
                        (0x168, "HitSpell"), (0x24e, "ReflectsDamage")] {
        if c.level_word(data, off, lvl, &format!("AttackerItemData {what}"))? > 0 {
            return Ok(true);
        }
    }
    Ok(seasonal || bdata(c, data, 0xa0, "BuildingData +0xa0 AOESpell")? != 0
        || bdata(c, data, 0x4f0, "BuildingData +0x4f0 SpellOnNearbyDamage")? != 0)
}

/// Whether the data takes up any housing space at level `lvl`.
fn housing(c: &mut impl Mem, data: Ptr, lvl: i32) -> R<bool> {
    for off in [0xe0, 0xe8, 0xf0] {
        if blevel(c, data, off, lvl, "BuildingData housing")? > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Enables or disables a component and marks it on the owner.
fn enable(c: &mut impl Mem, b: &Born, comp: Ptr, ty: u64, on: bool) -> R<()> {
    w8(c, comp + 0x10, on as u8)?;
    owner_bit(c, b.ch, ty, on)
}

pub(super) fn owner_bit(c: &mut impl Mem, owner: Ptr, ty: u64, on: bool) -> R<()> {
    let mask = c.i32(owner, 0x34, "obj+0x34 component mask")?;
    w32(c, owner + 0x34, if on { mask | 1 << ty } else { mask & !(1 << ty) })
}

/// A component that is not simulated. Only its slot and the owner's enabled bit matter.
fn other(c: &mut impl Mem, b: &Born, ty: u64, on: Option<bool>) -> R<()> {
    let Some(on) = on else { return Ok(()) };
    let at = b.ch + 0x38 + 8 * ty;
    w64(c, at, b.addr(at)?)?;
    owner_bit(c, b.ch, ty, on)
}

/// Applies a building's JSON entry: level, locked flag, full hitpoints for that level and position.
fn load(c: &mut impl Mem, b: &Born, data: Ptr, j: &Value) -> R<()> {
    let bld = b.ch;
    let num = |k: &str| j[k].as_i64().unwrap_or(0) as i32;
    let (json_lvl, x, y) = (num("lvl"), num("x"), num("y"));
    let lvl = json_lvl.max(0);
    upgrade::load_timer(c, bld, j)?;
    w32(c, bld + 0x158, lvl)?;
    w8(c, bld + 0x166, (j["locked"].as_bool() == Some(true)) as u8)?;
    let mini = mini_level::loaded(c, data, lvl, j)?;
    w32(c, bld + 0x22c, mini)?;
    if b.hp != 0 {
        let hp = blevel(c, data, 0x2f0, lvl, "BuildingData +0x2f0 Hitpoints")? as i32 + mini_level::hitpoints(c, bld)?;
        for off in [0x18, 0x1c, 0x20] {
            w32(c, b.hp + off, hp.wrapping_mul(100))?;
        }
        let regen = blevel(c, data, 0x320, lvl, "BuildingData +0x320 RegenTime")? as i32;
        w32(c, b.hp + 0x24, regen)?;
    }
    let seasonal = bdata(c, data, 0x121, "BuildingData +0x121 SeasonalDefense")? != 0;
    let weapon = super::weapon::weapon_for(c, bld, data, lvl, j)? != 0;
    if weapon {
        other(c, b, T_WEAPON, Some(true))?;
    }
    if defenders(c, bld)?.is_some() {
        other(c, b, T_DEFENDERS, Some(true))?;
    }
    if c.ptr(bld, 0x38 + 8 * T_COMBAT, "bld combat slot")? == 0 && (weapon || has_combat(c, data, lvl, seasonal)?) {
        make_combat(c, b, true)?;
    }
    if c.ptr(bld, 0x38 + 8 * T_COMBAT, "bld combat slot")? != 0 {
        // A weapon keeps its own copy of the item on the building.
        let item = b.addr(if weapon { bld + 0x180 } else { b.combat + 0x18 })?;
        if weapon {
            w64(c, bld + 0x180, item)?;
        }
        w64(c, b.combat + 0x18, item)?;
    }
    upgrade::level_enables(c, b, json_lvl)?;
    let special = !seasonal && super::special::count(c, data, lvl)? > 0;
    other(c, b, T_ABILITY, special.then_some(true))?;
    let guarded = super::guardian::houses(c, data, lvl)?;
    other(c, b, super::guardian::T_GUARDIAN, guarded.then_some(true))?;
    w32(c, bld + 0x20, x << 9)?;
    w32(c, bld + 0x24, y << 9)?;
    let layout = layout_of(c, bld)?;
    crate::trap_ctor::layout_load(c, b, layout, bld)
}

fn layout_of(c: &mut impl Mem, bld: Ptr) -> R<Ptr> {
    c.ptr(bld, 0x38 + 8 * T_LAYOUT, "bld layout slot")
}

/// ObjMgr next-id word of buildings (type 0)
pub const BUILDING_NEXT_ID: u64 = 0x58;

/// Adds an object under its JSON id, advancing the id counter past it and seeding its random state.
pub fn add_loaded(c: &mut impl Mem, obj: Ptr, mgr: Ptr, id: u32, next: u64) -> R<()> {
    let n = c.i32(mgr, next, "ObjMgr next id")?;
    w32(c, mgr + next, n.max((id % 1_000_000) as i32 + 1))?;
    w32(c, obj + 0x30, id as i32)?;
    let level = c.ptr(mgr, 0x90, "ObjMgr+0x90")?;
    let gm = c.ptr(level, 0x58, "level+0x58")?;
    let seed = c.i32(gm, 0x70, "battle seed +0x70")?;
    let mut st = (seed as u32).wrapping_add(id);
    let mut v = 0;
    for _ in 0..4 {
        v = crate::idle_walk::logic_rand(&mut st, 0x7fff_ffff);
    }
    w32(c, obj + 0x114, v)
}
