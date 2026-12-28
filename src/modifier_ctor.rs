//! Creates the component that holds a unit's special abilities, with its abilities in priority order.
use super::char_ctor::{Born, CHAR_LEVEL, add_component, target_list_at, w32, w64};
use super::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use super::ability::data_has_property;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::seasonal::create;

pub const MODIFIER: u64 = 19;
const COUNT: u64 = 0x3c0;
const GIDS: u64 = 0x3c8;
const LEVELS: u64 = 0x3e0;

#[derive(Clone, Copy)]
pub struct AbilitySlot {
    pub at: Ptr,
    pub data: Ptr,
    pub gid: u32,
}

/// (column, bit, byte column): a byte column sets the bit when non-zero, an int one when above 0.
const ACTIVATE: [(u64, u32, bool); 20] = [
    (0x148, 1, false), (0x168, 2, true), (0x150, 4, false), (0x160, 8, false), (0x178, 0x10, false),
    (0x180, 0x20, false), (0x170, 0x40, true), (0x190, 0x80, true), (0x1a8, 0x100, true), (0x1c0, 0x200, true),
    (0x1c8, 0x400, false), (0x1e0, 0x800, false), (0x1d8, 0x1000, false), (0x1f0, 0x2000, true),
    (0x188, 0x8000, true), (0x1e8, 0x10000, false), (0x198, 0x20000, true), (0x1a0, 0x20_0000, true),
    (0x1d0, 0x4_0000, true), (0x218, 0x8_0000, true)];
const DEACTIVATE: [(u64, u32, bool); 14] = [
    (0x250, 4, false), (0x258, 2, false), (0x260, 0x10, false), (0x230, 8, true), (0x270, 0x40, true),
    (0x278, 0x8000, true), (0x268, 0x100, true), (0x290, 0x200, false), (0x298, 0x400, true), (0x288, 0x80, true),
    (0x2a0, 0x1000, false), (0x280, 0x2000, true), (0x2a8, 0x4000, true), (0x2b0, 0x1_0000, false)];

fn mask(c: &mut impl Mem, data: Ptr, lvl: i32, cols: &[(u64, u32, bool)]) -> R<u32> {
    let mut m = 0;
    for &(off, bit, byte) in cols {
        let v = c.level_word(data, off, lvl, "SpecialAbilityData flag column")?;
        if if byte { v != 0 } else { v > 0 } {
            m |= bit;
        }
    }
    let prox = c.level_word(data, 0x1f8, lvl, "ProximityRadius")? > 0
        || c.level_word(data, 0x200, lvl, "ProximityDeactivateRadius")? > 0;
    Ok(m | if prox { 0x10_0000 } else { 0 })
}

/// The ability a ctor builds: its address, SpecialAbilityData head, level row (+0x18) and level index.
pub struct NewAbility {
    pub at: Ptr,
    pub data: Ptr,
    pub row: Ptr,
    pub lvl: i32,
}

/// Writes only the non-zero fields and seeds the ability's random generator with the owner's gid. `heap` gives the
/// target lists' arrays.
pub fn ability_ctor(c: &mut impl Mem, n: &NewAbility, owner: Ptr, modifier: Ptr, heap: &impl Fn(Ptr) -> R<u64>)
                    -> R<()> {
    let (a, lvl) = (n.at, n.lvl);
    target_list_at(c, a + 0x70, heap)?;
    target_list_at(c, a + 0x90, heap)?;
    w32(c, a + 0x100, -1)?;
    w64(c, a + 0xe8, u64::MAX)?;
    w64(c, a + 0x128, u64::MAX)?;
    w64(c, a + 0x10, n.data)?;
    w64(c, a + 0x18, n.row)?;
    w64(c, a + 0x38, owner)?;
    let combat = combat_getter(c, owner)?;
    w64(c, a + 0x40, combat)?;
    let hp = hitpoint_getter(c, owner)?;
    w64(c, a + 0x48, hp)?;
    w64(c, a + 0x50, modifier)?;
    w32(c, a + 0x58, lvl)?;
    let on = mask(c, n.data, lvl, &ACTIVATE)?;
    w32(c, a + 0x144, on as i32)?;
    let time = c.level_word(n.data, 0x248, lvl, "DeactivateAfterTime")?;
    let off = mask(c, n.data, lvl, &DEACTIVATE)? & !0x10_0000;
    let prox = if mask(c, n.data, lvl, &[])? != 0 { 0x2_0000 } else { 0 };
    let t = if time > 0 { 1 } else if time < 0 { 0x20 } else { 0 };
    w32(c, a + 0x148, (off | prox | t) as i32)?;
    if hp != 0 {
        let v = c.i32(hp, 0x20, "hp+0x20")?;
        w32(c, a + 0xfc, v)?;
    }
    // The owner has no gid yet. The extra 1 that the game's seeding adds after 16 s of program run time
    // is left out.
    let gid = c.i32(owner, 0x30, "obj+0x30 gid")?;
    w32(c, a + 0x14c, gid)
}

/// Starts every ability at the end of placement. The ability update that follows in the game is not simulated.
pub fn start_abilities(c: &mut impl Mem, order: &[Ptr]) -> R<()> {
    for &a in order {
        c.write(a + 0xd1, 1, 1, "ability+0xd1 started")?;
    }
    Ok(())
}

/// setLevel's modifier arm for character `owner` (CharacterData `data`, level index `lvl`): the abilities in the
/// modifier's list order (Priority +0x74, higher first, ties in creation order).
pub fn create_modifier(c: &mut impl Mem, b: &Born, data: Ptr, lvl: i32, slots: &[AbilitySlot]) -> R<Vec<Ptr>> {
    let owner = b.ch;
    let modifier = b.addr(owner + 0x38 + 8 * MODIFIER)?;
    let n = c.level_word(data, CHAR_LEVEL + COUNT, lvl, "CharacterData +0x3c0 abilities")?;
    let mut order: Vec<(i64, Ptr)> = Vec::new();
    for i in 0..n as u64 {
        let gid = c.level_word(data, CHAR_LEVEL + GIDS + i, lvl, "CharacterData +0x3c0 ability")? as u32;
        let alvl = c.level_word(data, CHAR_LEVEL + LEVELS + i, lvl, "CharacterData +0x3d0 ability level")? as i32 - 1;
        let Some(s) = slots.iter().find(|s| s.gid == gid && !order.iter().any(|o| o.1 == s.at)) else {
            return missing("special ability of a level without a recorded birth");
        };
        let n = NewAbility { at: s.at, data: s.data, row: b.row(s.at, gid, alvl)?, lvl: alvl };
        ability_ctor(c, &n, owner, modifier, &|a| b.addr(a))?;
        let pri = priority(c, s.data)?;
        let at = order.iter().position(|o| o.0 < pri).unwrap_or(order.len());
        order.insert(at, (pri, s.at));
    }
    add_component(c, owner, modifier, MODIFIER)?;
    Ok(order.into_iter().map(|o| o.1).collect())
}

/// Builds the listed (ability gid, level index) pairs at `slots` and inserts them into `order`.
pub fn add_all(c: &mut impl Mem, b: &Born, modifier: Ptr, list: impl Iterator<Item = (u32, i32)>, slots: &[AbilitySlot],
               order: &mut Vec<Ptr>) -> R<()> {
    for (gid, lvl) in list {
        let Some(s) = slots.iter().find(|s| s.gid == gid && !order.contains(&s.at)) else {
            return missing("given ability without a birth record");
        };
        let n = NewAbility { at: s.at, data: s.data, row: b.row(s.at, gid, lvl)?, lvl };
        create(c, &n, b.ch, modifier, order, &|a| b.addr(a))?;
    }
    Ok(())
}

/// At a squad deploy each member takes the squad's abilities, getting an ability component first if it has none.
pub fn give_squad(c: &mut impl Mem, b: &Born, given: &[(u32, i32)], slots: &[AbilitySlot], order: &mut Vec<Ptr>) -> R<()> {
    if given.is_empty() {
        return Ok(());
    }
    if modifier_lookup(c, b.ch)? == 0 {
        empty_modifier(c, b)?;
    }
    let modifier = modifier_lookup(c, b.ch)?;
    add_all(c, b, modifier, given.iter().copied(), slots, order)
}

pub fn empty_modifier(c: &mut impl Mem, b: &Born) -> R<()> {
    let modifier = b.addr(b.ch + 0x38 + 8 * MODIFIER)?;
    add_component(c, b.ch, modifier, MODIFIER)
}

/// Gives a spawned child one ability right after it is positioned. The child's own abilities are cleared first and a
/// component is created if it has none.
pub fn give_ability(c: &mut impl Mem, b: &Born, data: Ptr, lvl: i32, slot: &AbilitySlot) -> R<()> {
    let ch = b.ch;
    // The first level's row. A recorded row pointer is tagged.
    let first = b.row(slot.at, slot.gid, 0)? & ADDR_MASK;
    let clears = data_has_property(c, first, 0x3b)?;
    if clears {
        w32(c, ch + 0x20c, 0)?;
        w32(c, ch + 0x21c, 0)?;
    }
    let mut modifier = modifier_lookup(c, ch)?;
    if modifier == 0 {
        modifier = b.addr(ch + 0x38 + 8 * MODIFIER)?;
        add_component(c, ch, modifier, MODIFIER)?;
    } else if !clears {
        return missing("unsupported given ability beside a child's own abilities");
    }
    let n = NewAbility { at: slot.at, data, row: b.row(slot.at, slot.gid, lvl)?, lvl };
    ability_ctor(c, &n, ch, modifier, &|a| b.addr(a))?;
    // The child has no gid until it is added, so the seed is 0.
    w32(c, slot.at + 0x14c, 0)
}

/// Abilities are ordered by their `Priority`.
pub fn priority(c: &mut impl Mem, data: Ptr) -> R<i64> {
    c.level_word(data, 0x74, 0, "SpecialAbilityData +0x74 Priority")
}
