//! Builds the Crafting Station's abilities when they are missing and keeps them running up to the point where the run
//! starts.
use super::env::BattleEnv;
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use crate::modifier_ctor::NewAbility;
use crate::memory::Overlay;
use crate::memory::Memory;
use crate::seasonal::{create, game_flag};
use serde_json::Value;

const BUILDING: u8 = 3;
const LIST: u8 = 37;
const ABILITY: u8 = 38;
/// Modifier component +0xd0 (type 19) of the owner.
const MODIFIER: u64 = 0xd0;

/// One ability of a station's list (python/cocsim/replay/stations.py): its data head and level row addresses.
#[derive(Clone)]
pub struct Entry {
    pub gid: u32,
    pub level: i32,
    pub game: bool,
    pub data: Ptr,
    pub row: Ptr,
    pub extras: Vec<Entry>,
}

/// A Crafting Station (building GlobalID) and its abilities in creation order.
#[derive(Clone)]
pub struct Station {
    pub gid: u32,
    pub abilities: Vec<Entry>,
}

/// Reads the station list from the abilities file.
pub fn stations(v: &Value) -> Vec<Station> {
    fn entry(e: &Value) -> Option<Entry> {
        Some(Entry { gid: e["gid"].as_u64()? as u32, level: e["level"].as_i64()? as i32, game: e["game"].as_bool().unwrap_or(false),
                     data: e["data"].as_u64()?, row: e["row"].as_u64()?,
                     extras: e["extras"].as_array().into_iter().flatten().filter_map(entry).collect() })
    }
    v["stations"].as_array().into_iter().flatten().filter_map(|s| Some(Station {
        gid: s["gid"].as_u64()? as u32,
        abilities: s["abilities"].as_array()?.iter().filter_map(entry).collect(),
    })).collect()
}

/// Reads data definitions given as address and hex bytes.
pub fn served_defs(v: &Value) -> Vec<(u64, Vec<u8>)> {
    let hex = |s: &str| (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect();
    v["defs"].as_object().into_iter().flatten()
        .filter_map(|(a, b)| Some((a.parse().ok()?, hex(b.as_str()?)))).collect()
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn building(img: &Image, gid: u32) -> Option<Ptr> {
    img.objs.iter().find(|(_, o)| o.pool == BUILDING && o.bytes.len() >= 0x34
        && u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()) == gid).map(|(a, _)| *a)
}

/// The AbilityList record of `mods` (key owner | 5): +0 count, +8 the component, +0x10 every ability.
fn list_record(mods: Ptr, order: &[Ptr]) -> Obj {
    let mut b = vec![0u8; 0x10 + 8 * order.len().max(8)];
    b[0..4].copy_from_slice(&(order.len() as u32).to_le_bytes());
    b[8..16].copy_from_slice(&mods.to_le_bytes());
    for (i, a) in order.iter().enumerate() {
        b[0x10 + 8 * i..0x18 + 8 * i].copy_from_slice(&a.to_le_bytes());
    }
    Obj { pool: LIST, bytes: b }
}

/// One stage over `img` keeping only the writes into ability objects; returns the activations that made extras.
fn stage(img: &mut Image, overlay: &Overlay, f: impl FnOnce(&mut BattleEnv) -> R<()>) -> R<Vec<Ptr>> {
    let (writes, made) = {
        let mut env = BattleEnv::new(Memory::new(img, overlay, None));
        env.season = Some(Vec::new());
        f(&mut env)?;
        (std::mem::take(&mut env.m.writes), env.season.take().unwrap_or_default())
    };
    for (a, v) in writes {
        if img.objs.holding(a).is_some_and(|(_, o)| o.pool == ABILITY) {
            img.poke(a, v);
        }
    }
    Ok(made)
}

/// Where a station's built abilities live (the client allocator's answers).
pub trait AbilityHeap {
    /// Address and size of the station's `k`-th constructed ability.
    fn object(&mut self, k: u64) -> (Ptr, usize);
    /// The heap array a target list stores at `at`.
    fn array(&self, at: Ptr) -> u64;
}

/// Creates ability `e` for the station. `slot` counts the station's objects.
fn construct(img: &mut Image, overlay: &Overlay, owner: Ptr, mods: Ptr, heap: &mut dyn AbilityHeap, slot: &mut u64,
             e: &Entry, order: &mut Vec<Ptr>) -> R<Ptr> {
    let (at, len) = heap.object(*slot);
    *slot += 1;
    img.objs.get_or_insert_with(at, ||Obj { pool: ABILITY, bytes: vec![0; len] });
    let n = NewAbility { at, data: e.data, row: e.row, lvl: e.level };
    let mut o = order.clone();
    let heap = &*heap;
    stage(img, overlay, |c| create(c, &n, owner, mods, &mut o, &|a| Ok(heap.array(a))))?;
    *order = o;
    img.synth.insert(owner | 5, list_record(mods, order));
    Ok(at)
}

/// `build` with the abilities where `heap` puts them; the station's owner when built.
pub fn build_on(img: &mut Image, overlay: &Overlay, st: &Station, heap: &mut dyn AbilityHeap) -> R<Option<Ptr>> {
    let Some(owner) = building(img, st.gid) else { return missing("station building not in the village") };
    let b = &img.objs[&owner].bytes;
    let (mods, hp) = (u64_at(b, MODIFIER as usize) & ADDR_MASK, u64_at(b, 0x48) & ADDR_MASK);
    if img.synth.contains_key(&(owner | 5)) {
        return Ok(None);
    }
    if mods == 0 {
        return missing("station without a modifier component (+0xd0)");
    }
    let (hp_now, hp_base) = (hp_word(img, hp, 0x20), hp_word(img, hp, 0x18));
    set_hp(img, hp, hp_base);
    let (mut slot, mut order) = (0, Vec::new());
    let mut made = Vec::new();
    // a station without a crafted defense has an empty list, not none
    img.synth.insert(owner | 5, list_record(mods, &order));
    for e in &st.abilities {
        made.push((construct(img, overlay, owner, mods, heap, &mut slot, e, &mut order)?, e));
    }
    for &(at, e) in made.iter().filter(|(_, e)| e.game) {
        if stage(img, overlay, |c| game_flag(c, at, true))?.contains(&at) {
            for x in &e.extras {
                construct(img, overlay, owner, mods, heap, &mut slot, x, &mut order)?;
            }
        }
        // a health override leaves the recorded hitpoints
        if has_override(img, overlay, at)? {
            set_hp(img, hp, hp_now);
        }
    }
    set_hp(img, hp, hp_now);
    Ok(Some(owner))
}

fn has_override(img: &mut Image, overlay: &Overlay, ab: Ptr) -> R<bool> {
    let mut env = BattleEnv::new(Memory::new(img, overlay, None));
    let row = env.ptr(ab, 0x18, "ability+0x18 data")?;
    crate::ability::data_has_property(&mut env, row, 0x3e)
}

fn hp_word(img: &Image, hp: Ptr, off: usize) -> u32 {
    img.objs.get(&hp).map_or(0, |o| u32::from_le_bytes(o.bytes[off..off + 4].try_into().unwrap()))
}

fn set_hp(img: &mut Image, hp: Ptr, v: u32) {
    for (i, b) in v.to_le_bytes().iter().enumerate() {
        img.poke(hp + 0x20 + i as u64, *b);
    }
}
