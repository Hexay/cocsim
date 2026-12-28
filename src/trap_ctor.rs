//! Creating and loading a trap, with its trigger and layout components. The per-village trap registry is not modelled.
use super::char_ctor::{Born, add_component, base_ctor, component, w8, w32, w64};
use super::mem::{Mem, Ptr, R, missing};
use super::range::level_index;
use serde_json::Value;

const VT_TRAP: u64 = 0x188be98;
const VT_TRIGGER: u64 = 0x188d020;
pub const VT_LAYOUT: u64 = 0x188cb20;
/// component type ids (vt+0x28): trigger 8, layout 13
const T_TRIGGER: u64 = 8;
const T_LAYOUT: u64 = 13;
const T_MODIFIER: u64 = 19;
/// Offset of the next id for traps in the object manager.
pub const TRAP_NEXT_ID: u64 = 0x68;
const G_TRIGGER_MODULO: u64 = 0x734;
const G_SMART_SPRING: u64 = 0x5a9;
/// Per-layout key suffix of a trap, which is not the same as a building's.
fn layout_key(stem: &str, i: usize, draft: bool) -> String {
    match (i, draft) {
        (0, false) => stem.into(),
        (0, true) => format!("{stem}_draft"),
        (1, false) => format!("{stem}_war"),
        (1, true) => format!("{stem}_draft_war"),
        (_, false) => format!("{stem}{i}"),
        (_, true) => format!("{stem}_d{i}"),
    }
}

/// The trap and its two components (zeroed objects at the allocator's addresses).
pub struct TrapAt {
    pub trap: Ptr,
    pub trigger: Ptr,
    pub layout: Ptr,
}

fn sdata(c: &mut impl Mem, d: Ptr, off: u64, what: &str) -> R<i64> {
    c.def_word(d, off, what)
}

fn ldata(c: &mut impl Mem, d: Ptr, off: u64, lvl: i32, what: &str) -> R<i64> {
    c.level_word(d, off, lvl, what)
}

/// Whether the trap does damage or ejects by itself.
fn hurts(c: &mut impl Mem, d: Ptr) -> R<bool> {
    if ldata(c, d, 0x1d8, 0, "TrapData +0x1d8 DamageRadius")? >= 1 || ldata(c, d, 0x270, 0, "TrapData +0x270 Projectile")? != 0
        || sdata(c, d, 0x228, "TrapData +0x228 Spell")? != 0 {
        return Ok(true);
    }
    Ok(ldata(c, d, 0x208, 0, "TrapData +0x208 EjectHousingLimit")? > 0)
}

pub fn trap_ctor(c: &mut impl Mem, b: &Born, at: &TrapAt, data: Ptr, level: Ptr) -> R<()> {
    let t = at.trap;
    base_ctor(c, b, data, level)?;
    w64(c, t, b.vt(VT_TRAP))?;
    w32(c, t + 0x130, -1)?;
    w32(c, t + 0x138, -1)?;
    let tr = at.trigger;
    component(c, tr, b.vt(VT_TRIGGER), t)?;
    w32(c, tr + 0x18, -1)?;
    let radius = sdata(c, data, 0xc0, "TrapData +0xc0 TriggerRadius")? as i32;
    w32(c, tr + 0x1c, radius)?;
    let min = ldata(c, data, 0x220, 0, "TrapData +0x220 MinTriggerHousingLimit")? as i32;
    w32(c, tr + 0x20, min)?;
    let air = ldata(c, data, 0x1c8, 0, "TrapData +0x1c8 AirTrigger")? as u8;
    let ground = ldata(c, data, 0x1c9, 0, "TrapData +0x1c9 GroundTrigger")? as u8;
    w8(c, tr + 0x29, air)?;
    w8(c, tr + 0x2a, ground)?;
    let h = hurts(c, data)?;
    w8(c, tr + 0x2b, h as u8)?;
    // `TriggerTickModulo` when set, else the global `TRIGGER_MODULO`.
    let modulo = sdata(c, data, 0x300, "TrapData +0x300 TriggerTickModulo")? as i32;
    let modulo = if modulo != 0 { modulo } else { c.global_i32(G_TRIGGER_MODULO)? };
    w32(c, tr + 0x14, modulo)?;
    add_component(c, t, tr, T_TRIGGER)?;
    component(c, at.layout, b.vt(VT_LAYOUT), t)?;
    add_component(c, t, at.layout, T_LAYOUT)?;
    let spawns = ldata(c, data, 0x1b8, 0, "TrapData +0x1b8 NumSpawns")? as i32;
    w32(c, t + 0x144, spawns)?;
    let ms = sdata(c, data, 0x2ac, "TrapData +0x2ac SpawnInitialDelayMs")? as i32;
    w32(c, t + 0x148, (if ms < 0 { ms + 63 } else { ms }) >> 6)
}

fn flag(j: &Value, k: &str) -> bool {
    j[k].as_bool() == Some(true)
}

/// A JSON number as the client reads it (a float is cut).
fn int(j: &Value, k: &str) -> Option<i32> {
    j[k].as_i64().or_else(|| j[k].as_f64().map(|f| f as i64)).map(|v| v as i32)
}

/// Loads a trap from its JSON. Builder Base traps and the build timer are not handled.
pub fn trap_load(c: &mut impl Mem, b: &Born, at: &TrapAt, data: Ptr, j: &Value) -> R<()> {
    let t = at.trap;
    let count = sdata(c, data, 0xc8, "TrapData +0xc8 level count")? as i32;
    let lvl = int(j, "lvl").unwrap_or(0);
    if lvl < -1 {
        return missing("illegal trap level");
    }
    let lvl = lvl.min(count - 1);
    let alt = (sdata(c, data, 0x2a0, "TrapData +0x2a0 SpawnedCharAir")? != 0
        && sdata(c, data, 0x298, "TrapData +0x298 SpawnedCharGround")? != 0)
        || ldata(c, data, 0x2c6, 0, "TrapData +0x2c6 HasAltMode")? != 0;
    if alt {
        for i in 0..14 {
            w8(c, t + 0x1c8 + i as u64, flag(j, &layout_key("air_mode", i, false)) as u8)?;
            w8(c, t + 0x1d6 + i as u64, flag(j, &layout_key("air_mode", i, true)) as u8)?;
        }
        let level = c.ptr(t, 0x8, "trap+0x8 level")?;
        let idx = level_index(c, level)?;
        let on = c.u8(t, 0x1c8 + idx as u64, "trap+0x1c8 air mode")?;
        w8(c, at.trigger + 0x29, on)?;
        w8(c, at.trigger + 0x2a, on ^ 1)?;
    }
    if sdata(c, data, 0xc4, "TrapData +0xc4 DirectionCount")? > 0 {
        for i in 0..14 {
            for (draft, off) in [(false, 0x158), (true, 0x190)] {
                if let Some(d) = int(j, &layout_key("trapd", i, draft)) {
                    w32(c, t + off + 4 * i as u64, d)?;
                }
            }
        }
    }
    if c.global_u8(G_SMART_SPRING)? != 0 && ldata(c, data, 0x208, 0, "TrapData +0x208 EjectHousingLimit")? > 0 {
        let v = ldata(c, data, 0x208, lvl, "TrapData +0x208 EjectHousingLimit")? as i32;
        w32(c, at.trigger + 0x24, v)?;
    }
    w8(c, t + 0x1e4, flag(j, "needs_repair") as u8)?;
    // under upgrade: it never fires (trap_tick.rs); one being built for the first time (level -1) is not
    let building = int(j, "const_t").is_some();
    w8(c, t + 0x1e5, (building && lvl != -1) as u8)?;
    if building {
        w32(c, t + 0x11c, int(j, "worker_id").unwrap_or(0))?;
        w8(c, t + 0x124, flag(j, "temp_worker") as u8)?;
    }
    if !j["sp_stmp_upg"].is_null() {
        w8(c, t + 0x1e6, flag(j, "sp_stmp_upg") as u8)?;
    }
    set_level(c, b, t, data, lvl, count)?;
    w32(c, t + 0x20, (j["x"].as_i64().unwrap_or(0) as i32) << 9)?;
    w32(c, t + 0x24, (j["y"].as_i64().unwrap_or(0) as i32) << 9)?;
    layout_load(c, b, at.layout, t)
}

/// The level is clamped to the table. A trap with abilities at that level gets a modifier component, though its
/// abilities are not modelled.
fn set_level(c: &mut impl Mem, b: &Born, t: Ptr, data: Ptr, lvl: i32, count: i32) -> R<()> {
    let lvl = if lvl < 1 { 0 } else { lvl.min(count - 1) };
    w32(c, t + 0x140, lvl)?;
    let spawns = ldata(c, data, 0x1b8, lvl, "TrapData +0x1b8 NumSpawns")? as i32;
    w32(c, t + 0x144, spawns)?;
    if ldata(c, data, 0x180, lvl, "TrapData +0x180 SpecialAbilities at level")? != 0 {
        let slot = t + 0x38 + 8 * T_MODIFIER;
        if c.ptr(t, 0x38 + 8 * T_MODIFIER, "trap modifier slot")? != 0 {
            return missing("unsupported trap modifier refresh");
        }
        let m = b.addr(slot)?;
        add_component(c, t, m, T_MODIFIER)?;
    }
    Ok(())
}

/// Loads the layout for an object whose JSON has only x and y. Other layouts stay empty.
pub fn layout_load(c: &mut impl Mem, b: &Born, layout: Ptr, owner: Ptr) -> R<()> {
    let level = c.ptr(owner, 0x8, "obj+0x8 level")?;
    let village = c.i32(owner, 0x2c, "obj+0x2c village")?;
    let idx = c.i32(level, if village == 1 { 0x3c4 } else { 0x3bc }, "level+0x3bc layout")?;
    if !(0..14).contains(&idx) {
        return missing("trap layout index out of range");
    }
    let slot = layout + 0x88 + 8 * idx as u64;
    w64(c, slot, b.addr(slot)?)
}
