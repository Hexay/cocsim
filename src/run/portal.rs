//! The Clan Castle portal left by a destroyed siege machine.
use super::birth::{PlaceCmd, def_gid, level_mgr, stage};
use super::bunker::{slot_record, slots_of};
use super::tally::Tally;
use crate::bunker::{CARRIER, Slot};
use crate::bunker_ctor::bunker_of;
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Mem, Ptr};
use crate::memory::Overlay;
use crate::siege_portal::{BUNKER_SIZE, PORTAL, PORTAL_BUNKER, PORTAL_SIZE, portal_init, portal_slots, siege_portal};
use crate::step::DEF_SIEGE;
use crate::troop_place::add_object;

const CHARACTER: u8 = 0;
const PORTAL_HEAP: Ptr = 0x72_0000_0000_0000;
pub(super) const FAKE_DEF: Ptr = 0x62_0000_0000_0000;
/// ObjMgr next id of type 5 (+0x58 + 4·type) and its GlobalID base
const NEXT_PORTAL: u64 = 0x6c;
const PORTAL_GID: u32 = 505_000_000;
/// LogicPlaceAlliancePortalCommand, and the run address key of its portal (no siege has this id)
pub(super) const PLACE_PORTAL: i32 = 7840;
const PLACED: u32 = 999_999;

/// The attacker's Clan Castle troops (war JSON `alliance_units`: CharacterData gid, level index, count) and its
/// housing capacity (`castle_total`).
#[derive(Clone, Default)]
pub struct Payload {
    pub units: Vec<(u32, i32, i32)>,
    pub capacity: i32,
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// The portal of the siege with GlobalID `gid`; its bunker is at +0x200.
fn portal_of(gid: u32) -> Ptr {
    PORTAL_HEAP + 0x400 * (gid % 1_000_000) as u64
}

/// The payload as slots on synthetic data heads (added to `img`), with their GlobalIDs.
fn units(img: &mut Image, p: &Payload) -> Vec<(Slot, u32)> {
    p.units.iter().map(|&(gid, level, count)| {
        let data = FAKE_DEF + 0x40 * gid as u64;
        img.defs.entry(data).or_insert_with(|| {
            let mut h = vec![0u8; 0x40];
            h[0x18..0x1c].copy_from_slice(&gid.to_le_bytes());
            h
        });
        (Slot { data, level, count }, gid)
    }).collect()
}

/// Units left in the attacker's Clan Castle when the siege machine dies. Approximation: units taken by other carriers
/// are not subtracted.
fn storage(img: &mut Image, overlay: &Overlay, ch: Ptr, payload: &Payload) -> Vec<(Slot, u32)> {
    let mut bk = 0;
    let _ = stage(img, overlay, |c| {
        let data = c.ptr(ch, 0x18, "char+0x18 data")?;
        if c.def_word(data, CARRIER, "no CharacterData carrier word")? != 0 {
            bk = bunker_of(c, ch)?;
        }
        Ok(())
    });
    let own: Option<Vec<(Slot, u32)>> = slots_of(img, bk)
        .and_then(|v| v.into_iter().map(|s| Some((s, def_gid(img, s.data)?))).collect());
    own.unwrap_or_else(|| units(img, payload))
}

/// The loaded data object with the same id as `data`.
pub(super) fn real_data(img: &Image, data: Ptr) -> Option<Ptr> {
    if data < FAKE_DEF || data >= FAKE_DEF + (1 << 40) {
        return Some(data);
    }
    let gid = def_gid(img, data)?;
    img.defs.keys().copied().find(|&a| (a < FAKE_DEF || a >= FAKE_DEF + (1 << 40)) && def_gid(img, a) == Some(gid))
}

/// Makes the portal of dying siege machine `ch` unless it already has one. `add` assigns a new id.
fn make_portal(img: &mut Image, overlay: &Overlay, ch: Ptr, gid: u32, payload: &Payload, add: bool) -> Result<bool, String> {
    if img.objs.contains_key(&portal_of(gid)) {
        return Ok(false);
    }
    let us = storage(img, overlay, ch, payload);
    let mut made = None;
    stage(img, overlay, |c| siege_portal(c, ch, &us, payload.capacity).map(|r| made = r)).map_err(|e| e.0)?;
    let Some((at, slots)) = made else { return Ok(false) };
    install(img, overlay, gid, at, payload.capacity, slots, true, add)
}

/// Places the attacker's portal at (x, y) when the level has none.
fn place_portal(img: &mut Image, overlay: &Overlay, cmd: &PlaceCmd, payload: &Payload, add: bool) -> Result<bool, String> {
    let us = units(img, payload);
    if us.iter().all(|u| u.0.count < 1) || payload.capacity < 1 {
        return Ok(false);
    }
    let mut slots = Vec::new();
    stage(img, overlay, |c| portal_slots(c, &us, payload.capacity).map(|s| slots = s)).map_err(|e| e.0)?;
    install(img, overlay, PLACED, (cmd.x, cmd.y), payload.capacity, slots, false, add)
}

/// None while the level already has a portal.
#[allow(clippy::too_many_arguments)]
fn install(img: &mut Image, overlay: &Overlay, gid: u32, at: (i32, i32), capacity: i32, slots: Vec<Slot>, siege: bool,
           add: bool) -> Result<bool, String> {
    if img.objs.values().any(|o| o.pool == PORTAL) {
        return Ok(false);
    }
    let (owner, bk) = (portal_of(gid), portal_of(gid) + 0x200);
    let mgr = level_mgr(img).map(|m| m.1).ok_or("no ObjMgr")?;
    img.objs.insert(owner, Obj { pool: PORTAL, bytes: vec![0; PORTAL_SIZE] });
    img.objs.insert(bk, Obj { pool: PORTAL_BUNKER, bytes: vec![0; BUNKER_SIZE] });
    let built = stage(img, overlay, |c| {
        portal_init(c, owner, bk, at, capacity, &slots, siege)?;
        if add {
            return add_object(c, owner, mgr, NEXT_PORTAL, PORTAL_GID);
        }
        let id = c.i32(mgr, NEXT_PORTAL, "ObjMgr next portal id")?;
        c.write(owner + 0x30, 4, PORTAL_GID.wrapping_add(id as u32).wrapping_sub(1) as u64, "portal gid")
    });
    if let Err(e) = built {
        img.objs.remove(&owner);
        img.objs.remove(&bk);
        return Err(e.0);
    }
    img.synth.insert(bk | 4, slot_record(&slots));
    Ok(true)
}

/// A siege of the image whose hitpoints are out: (character, GlobalID).
fn dead_sieges(img: &Image, overlay: &Overlay) -> Vec<(Ptr, u32)> {
    img.objs.of_pool(CHARACTER).filter(|(_, o)| o.bytes.len() >= 0x60).filter_map(|(&a, o)| {
        let data_gid = def_gid(img, u64_at(&o.bytes, 0x18) & ADDR_MASK)?;
        overlay.bdata.get(&data_gid)?.get(&DEF_SIEGE).filter(|&&v| v != 0)?;
        let hp = img.objs.get(&(u64_at(&o.bytes, 0x48) & ADDR_MASK)).filter(|h| h.bytes.len() >= 0x24)?;
        (i32_at(&hp.bytes, 0x20) <= 0).then_some((a, i32_at(&o.bytes, 0x30) as u32))
    }).collect()
}

/// The run's own siege deaths of this logic step (pure): their portals, before the bunkers tick.
pub fn run_portals(img: &mut Image, overlay: &Overlay, payload: &Payload, tally: &mut Tally) {
    if payload.units.is_empty() {
        return;
    }
    for (ch, gid) in dead_sieges(img, overlay) {
        match make_portal(img, overlay, ch, gid, payload, true) {
            Ok(true) => tally.tick("portal: built"),
            Ok(false) => {}
            Err(e) => tally.lost("portal", &e.to_string()),
        }
    }
}

/// The run's own command 7840.
pub(super) fn run_place(img: &mut Image, overlay: &Overlay, cmd: &PlaceCmd, payload: &Payload, tally: &mut Tally) {
    match place_portal(img, overlay, cmd, payload, true) {
        Ok(true) => tally.tick("place portal: built"),
        Ok(false) => tally.tick("place portal: nothing to place"),
        Err(e) => tally.lost("place portal", &e.to_string()),
    }
}
