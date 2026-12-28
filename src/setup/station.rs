//! Builds the Crafting Station's abilities at load from the base's list.
use super::Setup;
use super::alloc::Alloc;
use crate::ability::immunity_check;
use crate::hit::HitCalls;
use crate::hp_override::health_override;
use crate::mem::Mem;
use crate::ammo::refill;
use crate::object::{combat_getter, modifier_lookup};
use crate::memory::Memory;

/// the setup's stages run the hitpoint code on the image itself
impl HitCalls for Memory<'_> {}
use crate::run::station::{AbilityHeap, Entry, Station, build_on, served_defs, stations};
use crate::mem::Ptr;
use serde_json::Value;

const BUILDING: u8 = 3;
/// unheld abilities and their target lists' arrays (station.rs HEAP / ARRAYS)
const SPARE: Ptr = 0x74_0000_0000_0000;
const ARRAYS: Ptr = 0xfe_0000_0000_0000;
const SIZE: usize = 0x150;

struct StationHeap<'a> {
    alloc: &'a dyn Alloc,
    spare: Ptr,
}

impl AbilityHeap for StationHeap<'_> {
    fn object(&mut self, k: u64) -> (Ptr, usize) {
        (self.spare + 0x200 * k, SIZE)
    }
    fn array(&self, at: Ptr) -> u64 {
        self.alloc.heap(at).unwrap_or(ARRAYS | (at & 0xffff_ffff_ffff))
    }
}

/// `v`: the `.abilities.json` (served heads / rows and the stations).
pub fn load_stations(s: &mut Setup, v: &Value) {
    for (a, b) in served_defs(v) {
        s.img.defs.entry(a).or_insert(b);
    }
    for (k, st) in stations(v).into_iter().enumerate() {
        place_abilities(s, k, st);
    }
}

/// Builds the abilities of building `st.gid`; `k` numbers its unheld address block.
pub(super) fn place_abilities(s: &mut Setup, k: usize, mut st: Station) {
    let own = |e: &mut Entry| if let Some((data, row)) = s.statics.ability(e.gid, e.level) {
        (e.data, e.row) = (data, row);
    };
    st.abilities.iter_mut().for_each(|e| {
        own(e);
        e.extras.iter_mut().for_each(own);
    });
    let st = &st;
    let owner = s.img.objs.iter().find(|(_, o)| o.pool == BUILDING && o.bytes.len() >= 0x34
        && u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()) == st.gid).map(|(a, _)| *a);
    let Some(owner) = owner else { return };
    let mut entries: Vec<&Entry> = st.abilities.iter().collect();
    entries.extend(st.abilities.iter().flat_map(|e| e.extras.iter()));
    for e in entries {
        if let Some(h) = s.statics.head_at(e.data) {
            s.img.defs.entry(e.data).or_insert(h);
        }
    }
    let mut heap = StationHeap { alloc: s.alloc, spare: SPARE + 0x4000 * k as u64 };
    if let Err(e) = build_on(&mut s.img, s.overlay, st, &mut heap) {
        *s.stops.entry(format!("station {}: {}", st.gid, e.0)).or_default() += 1;
        return;
    }
    // Applies the health override of station abilities.
    s.stage("station health override", |c| {
        let mods = modifier_lookup(c, owner)?;
        if mods != 0 && immunity_check(c, mods, 0x3e)? {
            let hp = c.ptr(owner, 0x48, "building+0x48 hitpoint")?;
            health_override(c, hp)?;
        }
        Ok(())
    });
    // Sets the ammo count from station abilities.
    s.stage("station ammo", |c| {
        let (mods, combat) = (modifier_lookup(c, owner)?, combat_getter(c, owner)?);
        if mods != 0 && combat != 0 && immunity_check(c, mods, 0x79)? { refill(c, combat) } else { Ok(()) }
    });
}
