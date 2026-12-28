//! Finds the shield zones from active spells at a point, which slow projectiles and reduce their damage.
use super::mem::{Ptr, R};
use super::tick_calls::TickCalls;

const NONE: i32 = 0x7fff_ffff;

/// SpellData per-level word at the spell's level: `[spell+0x18 data + off][spell+0x130]`.
fn level_word(c: &mut impl TickCalls, s: Ptr, off: u64, what: &str) -> R<i32> {
    let level = c.i32(s, 0x130, "spell+0x130 level")?;
    c.spell_level_word(s, off, level, what)
}

/// Returns (strength, percent) and writes them to `out`. Without a zone the strength is `i32::MAX`.
pub fn zone_modifier(c: &mut impl TickCalls, x: i32, y: i32, out: Ptr, what: &str) -> R<(i32, i32)> {
    let (mut strength, mut pct) = (NONE, 100);
    for s in c.spells()? {
        if c.u8(s, 0x15d, "spell+0x15d active")? == 0 || c.u8(s, 0x15e, "spell+0x15e ended")? != 0 {
            continue;
        }
        if level_word(c, s, 0x1b0, "SpellData+0x1b0 ShieldProjectileSpeed")? == 0 {
            continue;
        }
        let r = level_word(c, s, 0x170, "SpellData+0x170 Radius")?;
        let dx = c.i32(s, 0x20, "spell+0x20 x")?.wrapping_sub(x);
        let dy = c.i32(s, 0x24, "spell+0x24 y")?.wrapping_sub(y);
        let d2 = (dx.wrapping_mul(dx)).wrapping_add(dy.wrapping_mul(dy)) as u32;
        if dx.wrapping_abs() <= r && dy.wrapping_abs() <= r && d2 < r.wrapping_mul(r) as u32 {
            strength = strength.min(level_word(c, s, 0x1b0, "SpellData+0x1b0 ShieldProjectileSpeed")?);
            pct = 100 - level_word(c, s, 0x1b8, "SpellData+0x1b8 ShieldProjectileDamageMod")?;
        }
    }
    c.set_i32(out, 0, strength, what)?;
    c.set_i32(out, 4, pct, what)?;
    Ok((strength, pct))
}
