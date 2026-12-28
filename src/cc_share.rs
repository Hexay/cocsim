//! A carrier's shot takes one Clan Castle unit from its bunker and drops it where the shot lands.
use super::bunker::{CARRIER, Slot, slot_sort};
use super::bunker_ctor::bunker_of;
use super::mem::{Mem, Ptr, R, missing};
use super::shot::ShotCalls;
use super::step::DEF_SIEGE;

/// Returns None for a non-carrier and level -1 when no slot has a non-siege unit left.
pub fn carried(c: &mut impl ShotCalls, owner: Ptr) -> R<Option<(Ptr, i32)>> {
    let od = c.ptr(owner, 0x18, "char+0x18 data")?;
    if c.def_word(od, CARRIER, "no CharacterData carrier word")? == 0 {
        return Ok(None);
    }
    let bk = bunker_of(c, owner)?;
    if bk == 0 {
        return missing("unit carrier without a bunker");
    }
    share(c, bk).map(Some)
}

fn share(c: &mut impl ShotCalls, bk: Ptr) -> R<(Ptr, i32)> {
    let mut slots = c.bunker_slots(bk)?;
    if c.u8(bk, 0x7b, "bunker+0x7b sorted")? == 0 {
        slot_sort(c, &mut slots)?;
        c.write(bk + 0x7b, 1, 1, "bunker+0x7b")?;
    }
    if c.i32(bk, 0x38, "bunker+0x38 team")? != 0 {
        // the client leaves the level unwritten (stack garbage) for a defender's carrier
        return missing("unsupported defending carrier");
    }
    for i in 0..slots.len() {
        let s = slots[i];
        if s.data == 0 || s.count < 1 {
            continue;
        }
        c.write(bk + 0x78, 1, 1, "bunker+0x78")?;
        if c.def_word(s.data, DEF_SIEGE, "CharacterData vt+0xc0 class")? != 0 {
            continue;
        }
        remove_unit(&mut slots, s.data, s.level);
        if c.u8(bk, 0x79, "bunker+0x79 battle log")? != 0 {
            battle_log(c, bk)?;
        }
        c.set_bunker_slots(bk, slots)?;
        return Ok((s.data, s.level));
    }
    c.set_bunker_slots(bk, slots)?;
    Ok((0, -1))
}

/// Records the released unit's housing cost in the battle log.
fn battle_log(c: &mut impl Mem, bk: Ptr) -> R<()> {
    if c.global_i32(0x384)? != 0 {
        return missing("unsupported nonzero CC housing multiplier (globals +0x384)");
    }
    let owner = c.ptr(bk, 8, "bunker+8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
    c.write(log + 0x1e0, 1, 1, "battle log+0x1e0")
}

/// A slot that loses its last unit is removed.
pub fn remove_unit(slots: &mut Vec<Slot>, data: Ptr, level: i32) {
    if let Some(i) = slots.iter().position(|s| s.data == data && s.level == level) {
        if slots[i].count > 1 {
            slots[i].count -= 1;
        } else {
            slots.remove(i);
        }
    }
}
