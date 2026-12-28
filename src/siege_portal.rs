//! The Clan Castle portal a destroyed attacking siege machine leaves behind: it spawns near the death spot and releases
//! the troops carried from the attacker's Clan Castle. Sieges are left out, and troops are loaded in order while their
//! housing fits the capacity.
use super::bunker::{Slot, housing, unit_slot_sort};
use super::char_ctor::{w8, w32, w64};
use super::mem::{Mem, Ptr, R};
use super::mover::MoveCalls;
use super::object::hitpoint_getter;
use super::step::DEF_SIEGE;
use super::trap_tick::snap_passable;

/// Run-only pools of the portal (getType 5, memory.rs) and of its bunker.
pub const PORTAL: u8 = 42;
pub const PORTAL_BUNKER: u8 = 43;
pub const PORTAL_SIZE: usize = 0x138;
pub const BUNKER_SIZE: usize = 0x80;
/// KillSwitches SiegeUnloadMaxTime (loader default 0x6d6; engine `r61.siege_unload_max_ms`)
const UNLOAD_MAX_MS: i32 = 1750;
const SNAP: i32 = 0x600;

fn add_unit(slots: &mut Vec<Slot>, data: Ptr, level: i32) {
    match slots.iter_mut().find(|s| s.data == data && s.level == level) {
        Some(s) => s.count += 1,
        None => slots.push(Slot { data, level, count: 1 }),
    }
}

/// The portal's spot and slots, or None when no portal is made (not an attacker's siege, empty storage, no open subtile
/// nearby). `units` is the storage as (slot, GlobalID).
pub fn siege_portal(c: &mut impl MoveCalls, ch: Ptr, units: &[(Slot, u32)], capacity: i32)
                    -> R<Option<((i32, i32), Vec<Slot>)>> {
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    if c.def_word(data, DEF_SIEGE, "CharacterData vt+0xc0 == 3")? == 0 || units.iter().all(|u| u.0.count < 1) {
        return Ok(None);
    }
    let hp = hitpoint_getter(c, ch)?;
    if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != 0 {
        return Ok(None);
    }
    let (x, y) = (c.i32(ch, 0x20, "char+0x20 x")?, c.i32(ch, 0x24, "char+0x24 y")?);
    let Some(at) = snap_passable(c, x, y, SNAP)? else { return Ok(None) };
    Ok(Some((at, portal_slots(c, units, capacity)?)))
}

/// Loads a bunker from the stored `units`. Shared by the siege portal, a portal placed by command and the defending
/// Clan Castle.
pub fn portal_slots(c: &mut impl Mem,units: &[(Slot, u32)], capacity: i32) -> R<Vec<Slot>> {
    let mut sorted = units.to_vec();
    unit_slot_sort(c, &mut sorted)?;
    let mut slots: Vec<Slot> = Vec::new();
    for (u, _) in sorted {
        // vt+0xc0: the storage holds troops (0) and sieges (3)
        if u.data == 0 || u.count < 1 || c.def_word(u.data, DEF_SIEGE, "CharacterData vt+0xc0 == 3")? != 0 {
            continue;
        }
        let need = housing(c, u.data, u.level)?;
        for _ in 0..u.count {
            let mut used = 0;
            for s in &slots {
                used += housing(c, s.data, s.level)? * s.count;
            }
            if need <= (capacity - used).max(0) {
                add_unit(&mut slots, u.data, u.level);
            }
        }
    }
    Ok(slots)
}

/// A portal the attacker places directly (not `siege`) skips the siege flag and the unload reload.
pub fn portal_init(c: &mut impl Mem, owner: Ptr, bk: Ptr, at: (i32, i32), capacity: i32, slots: &[Slot], siege: bool)
                   -> R<()> {
    w32(c, owner + 0x20, at.0)?;
    w32(c, owner + 0x24, at.1)?;
    w64(c, bk + 8, owner)?;
    w32(c, bk + 0x20, capacity)?;
    w32(c, bk + 0x34, -1)?;
    for off in [0x79, 0x7b] {
        w8(c, bk + off, 1)?;
    }
    if !siege {
        return Ok(());
    }
    w8(c, bk + 0x7a, 1)?;
    unload_reload(c, bk, slots)
}

/// The unload interval is SiegeUnloadMaxTime / (n − 1) for n troops, when that is shorter than the normal interval.
fn unload_reload(c: &mut impl Mem, bk: Ptr, slots: &[Slot]) -> R<()> {
    let gaps = slots.iter().map(|s| s.count).sum::<i32>() - 1;
    if gaps > 0 && UNLOAD_MAX_MS < c.global_i32(0x108)?.wrapping_mul(gaps) {
        w32(c, bk + 0x34, UNLOAD_MAX_MS / gaps)?;
    }
    Ok(())
}
