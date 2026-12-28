//! Forces a unit to pick a new target after a short wait, or to drop its wall target.
use super::mem::{Mem, Ptr, R};
use super::target_tests::preferred_target;
use super::vt::data_type;

/// A negative `wait` uses the global default. Wall Breaker style preferences are left alone unless `keep_pref`.
pub fn forced_drop(m: &mut impl Mem, combat: Ptr, wait: i32, wall: bool, keep_pref: bool) -> R<()> {
    let pt = preferred_target(m, combat)?;
    if pt != 0 && !keep_pref && data_type(m, pt)? == 6 && m.u8(pt, 0x71, "PreferredTarget+0x71")? != 0 {
        return Ok(());
    }
    m.write(combat + 0x2a1, 1, wall as u64, "+0x2a1 wall drop")?;
    let wait = if wait < 0 { m.global_i32(0x664)? } else { wait };
    m.set_i32(combat, 0x2a8, wait, "+0x2a8 drop wait")?;
    if !wall {
        m.write(combat + 0x297, 1, 1, "+0x297 forced re-pick")?;
    }
    Ok(())
}
