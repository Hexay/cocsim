//! Placing a troop in two stages: create and add it, then initialise its combat.
use super::bunker_ctor::bunker_of;
use super::char_ctor::{Born, cdata, character_ctor, clevel, w8, w32, w64};
use super::step::DEF_SIEGE;
use super::idle_walk::logic_rand;
use super::mem::{Mem, Ptr, R, missing};
use super::modifier_ctor::{AbilitySlot, create_modifier, empty_modifier, give_squad, start_abilities};
use super::target_tests::is_hero;
use super::mover::atan2deg;

pub struct Place {
    pub data: Ptr,
    pub level: Ptr,
    /// client level index (the lab level − 1)
    pub lvl: i32,
    pub x: i32,
    pub y: i32,
    /// 0 for a deploy. A bunker release sets its team first, so the unit is set up as a defender.
    pub team: i32,
    /// A release or spell child rather than a deploy: no spawn idle, no deploy jumper path and no ability start.
    pub release: bool,
    /// Town Hall percent for data that scales by Town Hall.
    pub th_pct: Option<i32>,
}

/// ObjMgr +0x58 + 4·type: the next id; a character (type 1) gets gid 501e6 + id.
pub const NEXT_ID: u64 = 0x5c;
pub const GID_BASE: u32 = 501_000_000;

/// Sets level, HP and speed of a troop without army overrides. Defenders skip the equipment part.
fn set_level(c: &mut impl Mem, b: &Born, p: &Place, slots: &[AbilitySlot], order: &mut Vec<Ptr>) -> R<()> {
    let count = cdata(c, p.data, 0xc8, "CharacterData +0xc8 level count")? as i32;
    let lvl = p.lvl.min(count - 1).max(0);
    w32(c, b.ch + 0x140, lvl)?;
    let defender = c.i32(b.hp, 0x14, "hp+0x14 team")? != 0;
    if !defender && cdata(c, p.data, 0x408, "CharacterData +0x408 equipment")? != 0 {
        return missing("no CharacterData +0x408 equipment word");
    }
    let mut hp = clevel(c, p.data, 0x168, lvl, "CharacterData +0x168 Hitpoints")? as i32;
    if cdata(c, p.data, 0x318, "CharacterData +0x318 ScaleByTH")? != 0 {
        let Some(pct) = p.th_pct else { return missing("ScaleByTH: no avatar town hall") };
        let v = pct.wrapping_mul(hp);
        hp = if v < 200 { 1 } else { v / 100 };
        if pct.max(1) != 100 {
            return missing("unsupported ScaleByTH combat_init percent ≠ 100");
        }
    }
    let hp = hp * 100;
    // The current HP is clamped to the new maximum and then filled.
    for off in [0x18, 0x1c, 0x20] {
        w32(c, b.hp + off, hp)?;
    }
    w64(c, b.hp + 0x48, b.addr(b.hp + 0x48)?)?;
    w64(c, b.hp + 0x50, b.addr(b.hp + 0x50)?)?;
    // combat_init's first store: +0x18 = the level's AttackerItemData (data +0x108[lvl]); the rest is stage 2
    w64(c, b.combat + 0x18, b.addr(b.combat + 0x18)?)?;
    // Special abilities at this level create a modifier component.
    if clevel(c, p.data, 0x3d0, lvl, "CharacterData +0x3d0 SpecialAbilitiesLevel")? != 0 {
        if defender && is_hero(c, b.ch)? {
            // A defending hero's modifier has no abilities.
            empty_modifier(c, b)?;
        } else {
            *order = create_modifier(c, b, p.data, lvl, slots)?;
        }
    }
    if cdata(c, p.data, 0x29c, "CharacterData +0x29c")? > 0 {
        w32(c, b.ch + 0x180, 2000)?;
    }
    let speed = cdata(c, p.data, 0x220, "CharacterData +0x220 Speed")? as i32;
    w32(c, b.mov + 0x18 + 0x88, (speed << 4) / 1000)?;
    if defender {
        return Ok(());
    }
    // CharacterData +0x378 PreferredMovementTarget, a data pointer
    w64(c, b.mov + 0x170, b.addr(b.mov + 0x170)?)
}

/// A unit with speed 0 faces the map centre, or away from it on the defending team.
pub fn set_position(c: &mut impl Mem, b: &Born, p: &Place) -> R<()> {
    w32(c, b.ch + 0x20, p.x)?;
    w32(c, b.ch + 0x24, p.y)?;
    let pm = b.mov + 0x18;
    w32(c, pm + 0x58, p.x)?;
    w32(c, pm + 0x5c, p.y)?;
    if cdata(c, p.data, 0x220, "CharacterData +0x220 Speed")? != 0 {
        return Ok(());
    }
    let (mw, mh) = (c.i32(p.level, 0x18, "level+0x18 map w")?, c.i32(p.level, 0x1c, "level+0x1c map h")?);
    let a = atan2deg((((mw >> 1) & !0xff) - p.x, ((mh >> 1) & !0xff) - p.y));
    let a = if c.i32(b.hp, 0x14, "hp+0x14 team")? == 1 { (a + 180) % 360 } else { a };
    w32(c, pm + 0x54, a)
}

/// The GlobalID is `base` plus the type's counter, and it also seeds the object's random state.
pub fn add_object(c: &mut impl Mem, obj: Ptr, mgr: Ptr, next: u64, base: u32) -> R<()> {
    let m90 = c.ptr(mgr, 0x90, "ObjMgr+0x90")?;
    let m58 = c.ptr(m90, 0x58, "[ObjMgr+0x90]+0x58")?;
    let seed = c.i32(m58, 0x70, "battle seed +0x70")?;
    let id = c.i32(mgr, next, "ObjMgr next id")?;
    w32(c, mgr + next, id + 1)?;
    let gid = base.wrapping_add(id as u32);
    w32(c, obj + 0x30, gid as i32)?;
    let mut s = (seed as u32).wrapping_add(gid);
    let mut v = 0;
    for _ in 0..4 {
        v = logic_rand(&mut s, 0x7fff_ffff);
    }
    w32(c, obj + 0x114, v)
}

pub fn place_troop(c: &mut impl Mem, b: &Born, p: &Place, mgr: Ptr, slots: &[AbilitySlot], order: &mut Vec<Ptr>)
                   -> R<()> {
    place_member(c, b, p, mgr, &[], slots, order)
}

/// `place_troop` of a squad member that gets the squad's abilities `given` (gid, level index) after setLevel.
pub fn place_member(c: &mut impl Mem, b: &Born, p: &Place, mgr: Ptr, given: &[(u32, i32)], slots: &[AbilitySlot],
                    order: &mut Vec<Ptr>) -> R<()> {
    character_ctor(c, b, p.data, p.level)?;
    if !p.release {
        // `SpawnIdle` delay, as for the Troop Launcher.
        let idle = cdata(c, p.data, 0x240, "CharacterData +0x240 SpawnIdle")? as i32;
        w32(c, b.ch + 0x148, idle)?;
    }
    if p.team != 0 {
        w32(c, b.hp + 0x14, p.team)?;
        // A defending Miner walks on the surface and can be targeted.
        if cdata(c, p.data, 0x292, "CharacterData vt+0xe0 IsUnderground")? != 0 {
            w32(c, b.combat + 0x278, 0)?;
            w8(c, b.combat + 0x27c, 0)?;
            w8(c, b.mov + 0x198, 0)?;
        }
        let bk = bunker_of(c, b.ch)?;
        if bk != 0 {
            w32(c, bk + 0x38, p.team)?;
        }
    }
    set_level(c, b, p, slots, order)?;
    give_squad(c, b, given, slots, order)?;
    set_position(c, b, p)?;
    // the deploy's IsJumper arm is the driver's, after combat_init (run/hero.rs `jumper_pick`)
    if !p.release && cdata(c, p.data, 0x235, "CharacterData +0x235 NoClipping")? != 0 {
        return missing("no CharacterData +0x235 word");
    }
    add_object(c, b.ch, mgr, NEXT_ID, GID_BASE)?;
    // A bunker release starts no ability.
    if p.release {
        return Ok(());
    }
    start_abilities(c, order)
}

/// Stage 2: initialises combat for a new attacker.
pub fn place_combat(c: &mut impl Mem, b: &Born) -> R<()> {
    place_combat_geared(c, b, None)
}

/// `place_combat` for an attacking hero: `attack_speed` is the Σ of its items' AttackSpeedPercentage (item +0x140 at
/// the item level, char +0x200 / +0x210), combat +0x474.
pub fn place_combat_geared(c: &mut impl Mem, b: &Born, attack_speed: Option<i32>) -> R<()> {
    let (comb, d) = (b.combat, c.ptr(b.combat, 0x18, "combat+0x18 data")?);
    w64(c, comb + 0x80, b.addr(comb + 0x80)?)?;
    for (to, from, what) in [(0x190, 0x14, "data+0x14 PrepareSpeed"), (0x94, 0x24, "data+0x24 Damage"),
                             (0x468, 0x150, "data+0x150 WakeUpSpeed")] {
        let v = c.i32(d, from, what)?;
        w32(c, comb + to, v)?;
    }
    for (to, from, what) in [(0x27d, 0x104, "data+0x104 PreferredTargetNoTargeting"),
                             (0x296, 0x105, "data+0x105 SpawnOnAttack")] {
        let v = c.u8(d, from, what)?;
        w8(c, comb + to, v)?;
    }
    w8(c, comb + 0x295, 1)?;
    w32(c, comb + 0x4cc, 100)?;
    // +0x230 PreferredTarget = data +0xf8, a data pointer (its high half is the +0x234 store)
    w64(c, comb + 0x230, b.addr(comb + 0x230)?)?;
    let pct = c.i32(d, 0x100, "data+0x100 PreferredTargetDamageMod")?;
    w32(c, comb + 0x238, pct.wrapping_mul(100))?;
    let cd = c.i32(d, 0x17c, "data+0x17c SummonCooldown")?;
    w32(c, comb + 0x194, (if cd < 0 { cd + 7 } else { cd }) >> 3)?;
    if c.u8(d, 0xde, "data+0xde FightWithGroups")? != 0 && c.get_type(b.ch)? == 1 {
        c.write(comb + 0x2a3, 2, 0x101, "+0x2a3 / +0x2a4 group fight")?;
        let r = c.i32(d, 0x1b8, "data+0x1b8 TargetGroupsRadius")?;
        w32(c, comb + 0x324, r)?;
    }
    if c.u8(d, 0xda, "data+0xda AltAttackMode")? != 0 {
        w8(c, comb + 0x290, 1)?;
    }
    let slots = if c.u8(d, 0xd3, "data+0xd3 MultiTargets")? != 0 { c.i32(d, 0xec, "data+0xec NumMultiTargets")? } else { 1 };
    w32(c, comb + 0x24, slots)?;
    if c.i32(d, 0xf4, "data+0xf4 AmmoCount")? >= 1 {
        // no modifier: the layout's alt bit picks +0x1c over +0x18, in logic ticks rounded toward zero, at least 1
        let level = c.ptr(b.ch, 0x8, "obj+0x8 level")?;
        let layout = crate::range::level_index(c, level)?;
        let alt = c.i32(comb, 0x2ac, "combat+0x2ac alt modes")? >> (layout & 31) & 1 != 0;
        let t = c.i32(d, if alt { 0x1c } else { 0x18 }, "data+0x18 / +0x1c attack time")?;
        let ticks = ((if t < 0 { t + 63 } else { t }) >> 6).max(1);
        w32(c, comb + 0x264, ticks)?;
        w32(c, comb + 0x268, ticks)?;
    }
    let wake = c.i32(d, 0x204, "data+0x204 ActivateCombatOnDamageTaken")? >= 1
        || c.i32(d, 0x210, "data+0x210 ActivateAfterSeconds")? >= 1;
    let in_range = c.i32(d, 0x214, "data+0x214 ActivateCombatOnEnemyInRange")?;
    w8(c, comb + 0x27e, u8::from(!wake && in_range < 1))?;
    if in_range > 0 {
        return missing("no ActivateCombatOnEnemyInRange filter +0x88");
    }
    match attack_speed {
        Some(v) => w32(c, comb + 0x474, v)?,
        None if c.i32(b.ch, 0x20c, "char+0x20c equipment count")? > 0 => {
            return missing("no equipment attack speed +0x474");
        }
        None => {}
    }
    // `RetargetAfterHit` comes from data only for a siege owner.
    let cd = c.ptr(b.ch, 0x18, "char+0x18 data")?;
    // Buildings are never sieges.
    let siege = c.get_type(b.ch)? == 1 && c.def_word(cd, DEF_SIEGE, "CharacterData siege")? != 0;
    if c.u8(d, 0x25c, "data+0x25c RetargetAfterHit")? != 0 && siege {
        w8(c, comb + 0x291, 1)?;
    }
    Ok(())
}
