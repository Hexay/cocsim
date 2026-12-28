//! Building variants, such as the Archer or Wizard Town Hall, which add the current layout's special abilities to the
//! building.
use super::Setup;
use super::building::{T_ABILITY, owner_bit};
use super::guardian::layout;
use crate::char_ctor::w64;
use crate::run::station::Entry;
use crate::mem::{Mem, Ptr, R, missing};
use crate::memory::Overlay;
use serde_json::Value;

/// BuildingVariantData (table 0x76, no GlobalID column)
pub(super) const TABLE: u32 = 119;
const T_VARIANT: u64 = 24;
const KEY: &str = "building_variant";
/// JSON layout keys by layout index.
const LAYOUTS: [&str; 14] = ["0", "w", "s1", "s2", "s3", "s4", "ch", "aw", "s5", "s6", "s7", "s8", "lg", "lb"];
/// BuildingVariantData words; the ability list at ABILITIES + 2i (GlobalID) and + 1 (level index) is a pseudo column
const DEPRECATED: u64 = 0x68;
const BUILDING: u64 = 0x70;
const MIN_LEVEL: u64 = 0x78;
const MAX_LEVEL: u64 = 0x7c;
const COUNT: u64 = 0x8c;
const CHARACTER: u64 = 0xb0;
const CHARACTER_LEVEL: u64 = 0xb8;
const ABILITIES: u64 = 0x1000;

fn has(building: &Value) -> bool {
    building[KEY].is_object()
}

/// The variant `building` shows in this layout. None when it has none or the variant is not allowed for it.
pub fn current(replay: &Value, overlay: &Overlay, building: &Value) -> R<Option<u32>> {
    if !has(building) || replay["globals"]["Globals"]["EnableBuildingVariants"].as_bool() == Some(false) {
        return Ok(None);
    }
    let Some(key) = LAYOUTS.get(layout(&replay["level"]) as usize) else {
        return missing("layout index past the 14 keys (building variant)");
    };
    let gid = building[KEY][key].as_u64().unwrap_or(0) as u32;
    if gid == 0 {
        return Ok(None);
    }
    let Some(row) = overlay.bdata.get(&gid) else {
        return missing(format!("no BuildingVariantData for {gid}"));
    };
    let word = |off: u64| row.get(&off).copied().unwrap_or(0);
    let lvl = building["lvl"].as_i64().unwrap_or(0);
    let fits = word(DEPRECATED) == 0 && building["data"].as_i64() == Some(word(BUILDING))
        && (lvl <= word(MAX_LEVEL) || word(MAX_LEVEL) < 1) && word(MIN_LEVEL) <= lvl;
    let owned = word(CHARACTER) == 0 || {
        let levels = replay["defender"]["unit_upgrades"].as_array().into_iter().flatten();
        let own = levels.into_iter().find(|u| u["id"].as_i64() == Some(word(CHARACTER)));
        own.and_then(|u| u["cnt"].as_i64()).unwrap_or(0) >= word(CHARACTER_LEVEL) - 1
    };
    Ok((fits && owned).then_some(gid))
}

/// Adds the variant component to building `bld`, with the variant's abilities.
pub(super) fn load_variant(s: &mut Setup, bld: Ptr, gid: u32, replay: &Value) -> Vec<Entry> {
    let Some(j) = replay["level"]["buildings"].as_array().into_iter().flatten()
        .find(|j| j["id"].as_u64() == Some(gid as u64) && has(j)) else { return Vec::new() };
    let (overlay, alloc, mut found) = (s.overlay, s.alloc, Vec::new());
    s.stage("building variant", |c| {
        found = entries(replay, overlay, j)?;
        let slots = if found.is_empty() { &[T_VARIANT][..] } else { &[T_VARIANT, T_ABILITY] };
        for &ty in slots {
            let at = bld + 0x38 + 8 * ty;
            if c.ptr(at, 0, "bld component slot")? == 0 {
                let Some(comp) = alloc.words().word(at) else { return missing("allocator address (building variant)") };
                w64(c, at, comp)?;
                owner_bit(c, bld, ty, true)?;
            }
        }
        Ok(())
    });
    found
}

/// The variant's abilities in list order, the game system's.
fn entries(replay: &Value, overlay: &Overlay, building: &Value) -> R<Vec<Entry>> {
    let Some(row) = current(replay, overlay, building)?.and_then(|g| overlay.bdata.get(&g)) else { return Ok(Vec::new()) };
    let word = |off: u64| row.get(&off).copied().unwrap_or(0);
    Ok((0..word(COUNT).max(0) as u64).map(|i| Entry {
        gid: word(ABILITIES + 2 * i) as u32, level: word(ABILITIES + 2 * i + 1) as i32, game: true, data: 0, row: 0,
        extras: Vec::new(),
    }).collect())
}
