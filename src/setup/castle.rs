//! The defending Clan Castle. In a war its slots start empty and are filled when the battle command delivers the
//! defending troops.
use super::Setup;
use super::building::BUILDING;
use crate::bunker::Slot;
use crate::image::Obj;
use crate::char_ctor::{Born, component, w32, w64, w8};
use crate::run::bunker::slot_record;
use crate::mem::{ADDR_MASK, Mem, Ptr, R};
use crate::siege_portal::portal_slots;
use serde_json::Value;

pub const BUNKER: u8 = 39;
const SLOTS: u8 = 40;
const SPELL_TABLE: u32 = 26;
const MODE: u64 = 0x3c;
const VT_BUNKER: u64 = 0x188c470;
/// BuildingData per-level HousingSpace (setup_data.py BLD_LEVEL + 0xe0)
const HOUSING: u64 = super::building::BLD_LEVEL + 0xe0;

/// Builds the bunker of building `b` (JSON `j`, data `data`, level `lvl`) when the allocator holds one.
pub fn load_bunker(s: &mut Setup, b: &Born, data: Ptr, lvl: i32, j: &Value) {
    let slot = b.ch + 0x38 + 8 * 7;
    // the ctor stored the bunker's address in its slot (building.rs `other`): only such a building has one
    if s.img.holding(slot).is_none_or(|(base, _, by)| by[(slot - base) as usize..][..8].iter().all(|&x| x == 0)) {
        return;
    }
    let Some(bk) = s.make(s.alloc.child(b.ch, 0x38 + 8 * 7, BUNKER), BUNKER) else { return };
    if s.stage("bunker setup", |c| bunker(c, b, bk, data, lvl).and_then(|()| w32(c, bk + MODE, mode(j)))) {
        // the BunkerSlots record (bunker.rs slot_record): no slot; its length is the sampler's buffer
        s.img.synth.insert(bk | 4, Obj { pool: SLOTS, bytes: vec![0; super::alloc::pool_len(SLOTS)] });
    }
}

/// The castle's mode from the JSON. 1 means asleep, so no troops come out.
pub fn mode(j: &Value) -> i32 {
    j["mode"].as_i64().unwrap_or(0) as i32
}

fn bunker(c: &mut impl Mem, b: &Born, bk: Ptr, data: Ptr, lvl: i32) -> R<()> {
    component(c, bk, b.vt(VT_BUNKER), b.ch)?;
    w64(c, bk + 0x18, b.addr(bk + 0x18)?)?;
    w32(c, bk + 0x34, -1)?;
    w32(c, bk + 0x38, 1)?;
    w8(c, bk + 0x79, 1)?;
    let cap = c.level_word(data, HOUSING, lvl, "BuildingData HousingSpace")? as i32;
    w32(c, bk + 0x20, cap)
}

/// (gid, level, count) of the units in `au` that the castle can send out: donated spells are the owner's to cast.
pub fn castle_units(au: &Value) -> Vec<(u32, i32, i32)> {
    let word = |u: &Value, k: &str| u[k].as_i64().unwrap_or(0) as i32;
    au.as_array().into_iter().flatten()
        .map(|u| (word(u, "id") as u32, word(u, "lvl"), word(u, "cnt")))
        .filter(|(gid, ..)| gid / 1_000_000 != SPELL_TABLE)
        .collect()
}

/// Fills the castle with the units `au` ([{id, cnt, lvl}]), sorted, as long as they fit its capacity.
pub fn fill_castle(s: &mut Setup, au: &Value) {
    let owner = |o: &Obj| u64::from_le_bytes(o.bytes[8..16].try_into().unwrap()) & ADDR_MASK;
    let Some(bk) = s.img.objs.iter().filter(|(_, o)| o.pool == BUNKER)
        .find(|(_, o)| s.img.objs.get(&owner(o)).is_some_and(|b| b.pool == BUILDING)).map(|(a, _)| *a) else { return };
    let mut units = Vec::new();
    for (gid, level, count) in castle_units(au) {
        let Some(data) = s.def(gid) else {
            *s.stops.entry(format!("castle fill: no data head of {gid}")).or_default() += 1;
            return;
        };
        units.push((Slot { data, level, count }, gid));
    }
    let mut slots = Vec::new();
    let filled = s.stage("castle fill", |c| {
        let cap = c.i32(bk, 0x20, "bunker+0x20 capacity")?;
        slots = portal_slots(c, &units, cap)?;
        w8(c, bk + 0x7b, 1)
    });
    if filled {
        let mut rec = slot_record(&slots);
        rec.bytes.resize(super::alloc::pool_len(SLOTS).max(rec.bytes.len()), 0);
        s.img.synth.insert(bk | 4, rec);
    }
}
