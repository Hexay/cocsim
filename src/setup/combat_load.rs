//! Loads a building's combat settings from its JSON: attack mode, loaded ammo and aim angles.
use crate::char_ctor::w32;
use crate::mem::{Mem, Ptr, R};
use serde_json::Value;

/// JSON key infix for each base layout.
pub const LAYOUTS: [&str; 14] = ["", "_war", "2", "3", "4", "5", "_chal", "_arrw", "8", "9", "10", "11", "_leg", "_legb"];
const DRAFTS: [&str; 14] = ["_draft", "_draft_war", "_d2", "_d3", "_d4", "_d5", "_dchal", "_draft_arrw", "_d8", "_d9",
                            "_d10", "_d11", "_leg_d", "_legb_d"];
/// aim angle keys differ from the attack-mode ones at two layouts
const AIM: [&str; 14] = ["", "_war", "2", "3", "4", "5", "5_chal", "_arrw", "8", "9", "10", "11", "_leg", "_legb"];
const AIM_DRAFTS: [&str; 14] = ["_draft", "_draft_war", "_d2", "_d3", "_d4", "_d5", "_dchal", "_draft_arrw", "_d8",
                                "_d9", "_d10", "_d11", "_leg_d", "_legd_d"];

fn int(j: &Value, k: &str) -> i32 {
    j[k].as_i64().or_else(|| j[k].as_f64().map(|f| f as i64)).unwrap_or(0) as i32
}

pub fn combat_load(c: &mut impl Mem, comb: Ptr, j: &Value) -> R<()> {
    let d = c.ptr(comb, 0x18, "combat+0x18 data")?;
    if c.u8(comb, 0x290, "combat+0x290 alt attack mode")? != 0 {
        let bits = |keys: &[&str; 14], stem: &str| (0..14).filter(|&i| j[format!("{stem}{}", keys[i])].as_bool() == Some(true))
            .fold(0i32, |m, i| m | 1 << i);
        w32(c, comb + 0x2ac, bits(&LAYOUTS, "attack_mode"))?;
        w32(c, comb + 0x2b0, bits(&DRAFTS, "attack_mode"))?;
    }
    if c.i32(d, 0xf4, "data+0xf4 AmmoCount")? > 0 {
        w32(c, comb + 0x9c, int(j, "ammo"))?;
    }
    if c.i32(d, 0x134, "data+0x134 TargetingConeAngle")? > 0 {
        for i in 0..14 {
            w32(c, comb + 0x2b4 + 4 * i as u64, int(j, &format!("aim_angle{}", AIM[i])))?;
            w32(c, comb + 0x2ec + 4 * i as u64, int(j, &format!("aim_angle{}", AIM_DRAFTS[i])))?;
        }
    }
    Ok(())
}
