//! The attacker's cast-spell command: creates the spell, sets its level and position and adds it to the battle. Housing
//! and battle log updates are not modelled.
use super::char_ctor::{Born, base_ctor, clevel_at, w8, w32, w64};
use super::mem::{Mem, Ptr, R};
use super::troop_place::add_object;

const VT_SPELL: u64 = 0x188bc90;
/// ObjMgr +0x58 + 4·type for a spell (type 7); gid 507e6 + id.
const NEXT_ID: u64 = 0x74;
const GID_BASE: u32 = 507_000_000;

pub struct Cast {
    pub data: Ptr,
    pub level: Ptr,
    pub lvl: i32,
    pub x: i32,
    pub y: i32,
}

/// With `ScaleDeployEffects`, also stores the scaled radius and the hit duration. The buffer is only for Recall spells.
fn set_level(c: &mut impl Mem, b: &Born, s: &Cast) -> R<()> {
    let sp = b.ch;
    w32(c, sp + 0x130, s.lvl)?;
    if clevel_at(c, s.data, 0x2e2, 0, "SpellData +0x2e2 ScaleDeployEffects")? != 0 {
        let r = clevel_at(c, s.data, 0x170, s.lvl, "SpellData +0x170 Radius")? as i32 * 100;
        w32(c, sp + 0x168, (if r < 0 { r + 0x1ff } else { r }) >> 9)?;
        let hits = clevel_at(c, s.data, 0x178, s.lvl, "SpellData +0x178 NumberOfHits")? as i32;
        let span = if hits > 0 {
            let hit = clevel_at(c, s.data, 0x26c, 0, "SpellData +0x26c HitTimeMS")? as i32;
            (hit + clevel_at(c, s.data, 0x188, s.lvl, "SpellData +0x188 TimeBetweenHitsMS")? as i32 * hits) / 10
        } else {
            100
        };
        w32(c, sp + 0x16c, span)?;
    }
    if clevel_at(c, s.data, 0x418, s.lvl, "SpellData +0x418 RecallHousing")? >= 1 {
        w64(c, sp + 0x178, b.addr(sp + 0x178)?)?;
    }
    Ok(())
}

pub fn add_spell(c: &mut impl Mem, sp: Ptr, mgr: Ptr) -> R<()> {
    add_object(c, sp, mgr, NEXT_ID, GID_BASE)
}

/// The cast itself, after the army count. `cc` marks a Clan Castle spell.
pub fn cast_spell(c: &mut impl Mem, b: &Born, s: &Cast, mgr: Ptr, cc: bool) -> R<()> {
    let sp = b.ch;
    spell_ctor(c, b, s)?;
    let (mut x, mut y) = (s.x, s.y);
    if clevel_at(c, s.data, 0x2e3, 0, "SpellData +0x2e3 SnapToGrid")? != 0 {
        let snap = |v: i32| v - (if v < 0 { -(-v & 0x1ff) } else { v & 0x1ff }) + 0x100;
        (x, y) = (snap(x), snap(y));
    }
    w32(c, sp + 0x20, x)?;
    w32(c, sp + 0x24, y)?;
    w8(c, sp + 0x164, u8::from(cc))?;
    add_spell(c, sp, mgr)
}

pub fn spell_ctor(c: &mut impl Mem, b: &Born, s: &Cast) -> R<()> {
    let sp = b.ch;
    base_ctor(c, b, s.data, s.level)?;
    w64(c, sp, b.vt(VT_SPELL))?;
    w32(c, sp + 0x168, 100)?;
    w32(c, sp + 0x16c, 100)?;
    w8(c, sp + 0x161, 1)?;
    w64(c, sp + 0x1a0, u64::MAX)?;
    w32(c, sp + 0x1f0, -1)?;
    w32(c, sp + 0x1e0, -1)?;
    w32(c, sp + 0x1ac, 2)?;
    w8(c, sp + 0x165, 1)?;
    set_level(c, b, s)
}
