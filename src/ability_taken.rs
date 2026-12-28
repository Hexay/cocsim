//! Abilities that react to damage their team 0 owner takes.
use super::ability::data_has_property;
use super::hit::HitCalls;
use super::mem::{Ptr, R, missing};

pub fn damage_taken_counters(c: &mut impl HitCalls, mods: Ptr, d: i32) -> R<()> {
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        let data = c.ptr(ab, 0x18, "ability+0x18 data")?;
        if data_has_property(c, data, 0x32)? {
            return missing("unsupported damage spawn draw (property=0x32)");
        }
        let n = c.i32(ab, 0x134, "ability+0x134 damage taken")?.wrapping_add(d);
        c.set_i32(ab, 0x134, n, "no ability+0x134 damage taken word")?;
        if data_has_property(c, data, 0x33)? {
            c.ability_update(ab)?;
        }
    }
    Ok(())
}
