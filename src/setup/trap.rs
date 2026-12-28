//! Builds a trap from its base JSON entry and adds it under its JSON id.
use super::Setup;
use super::building::add_loaded;
use super::level::Lv;
use crate::char_ctor::Born;
use crate::mem::ADDR_MASK;
use crate::trap_ctor::{TRAP_NEXT_ID, TrapAt, trap_ctor, trap_load};
use serde_json::Value;

pub const TRAP: u8 = 2;
const TRIGGER: u8 = 23;
const LAYOUT: u8 = 24;

/// One JSON trap ({"data", "id", "lvl", "x", "y", …}).
pub fn load_trap(s: &mut Setup, lv: &Lv, j: &Value) {
    let num = |k: &str| j[k].as_i64().unwrap_or(0) as u32;
    let (gid, id) = (num("data"), num("id"));
    let Some(data) = s.def(gid) else {
        *s.stops.entry(format!("trap {gid}: no data head")).or_default() += 1;
        return;
    };
    let Some(trap) = s.make(s.alloc.object(TRAP, id), TRAP) else {
        *s.stops.entry("trap: no allocator answer".into()).or_default() += 1;
        return;
    };
    let child = |s: &mut Setup, off: u64, pool: u8| {
        let at = s.alloc.child(trap, off, pool);
        s.make(at, pool).unwrap_or(0)
    };
    // components at their slots: trigger type 8 (+0x78), layout type 13 (+0xa0)
    let at = TrapAt { trap, trigger: child(s, 0x78, TRIGGER), layout: child(s, 0xa0, LAYOUT) };
    let heap10 = s.alloc.heap(trap + 0x10).unwrap_or(0) & ADDR_MASK;
    let b = Born { ch: trap, combat: 0, hp: 0, mov: 0, heap10, delta: s.statics.delta(), dump: s.alloc.words() };
    let _ = s.stage("trap ctor", |c| trap_ctor(c, &b, &at, data, lv.level))
        && s.stage("trap load", |c| trap_load(c, &b, &at, data, j))
        && s.stage("addGameObject", |c| add_loaded(c, trap, lv.mgr, id, TRAP_NEXT_ID));
}
