//! The list of Town Hall buildings, kept for the whole battle. The Log Launcher aims at the first one.
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Ptr};
use super::env_shot::RUN_HEAP;

const BUILDING: u8 = 3;
const LEVEL: u8 = 28;
const OBJ_MGR: u8 = 33;
const LIST: u64 = 0x1a8;
/// Data id of the Town Hall class building.
const TOWN_HALL: u32 = 1_000_001;
const ARRAY: Ptr = 0x73_0000_0000_0000;

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// The active village's manager: level +0x68 + 8·level +0x490.
fn manager(img: &Image) -> Option<Ptr> {
    let (_, lv) = img.objs.iter().find(|(_, o)| o.pool == LEVEL && o.bytes.len() >= 0x494)?;
    let k = u32_at(&lv.bytes, 0x490) as usize;
    let mgr = u64_at(&lv.bytes, 0x68 + 8 * k.min(1)) & ADDR_MASK;
    img.objs.get(&mgr).filter(|o| o.pool == OBJ_MGR).map(|_| mgr)
}

/// (index +0x28, building) of every Town Hall of the image.
pub fn town_halls(img: &Image) -> Vec<(usize, Ptr)> {
    img.objs.iter().filter(|(_, o)| o.pool == BUILDING && o.bytes.len() >= 0x2c).filter_map(|(a, o)| {
        let head = img.defs.get(&(u64_at(&o.bytes, 0x18) & ADDR_MASK))?;
        (head.len() >= 0x1c && u32_at(head, 0x18) == TOWN_HALL).then(|| (u32_at(&o.bytes, 0x28) as usize, *a))
    }).collect()
}

/// Builds the list when the state does not already hold it.
pub fn seed_team_list(img: &mut Image) {
    let Some(mgr) = manager(img) else { return };
    if img.holding(mgr + LIST).is_some() {
        return;
    }
    let ths = town_halls(img);
    let n = ths.iter().map(|(i, _)| i + 1).max().unwrap_or(0);
    let mut data = vec![0u8; 8 * n.max(1)];
    for (i, a) in ths {
        data[8 * i..8 * i + 8].copy_from_slice(&a.to_le_bytes());
    }
    let mut head = vec![0u8; 0x10];
    head[0..8].copy_from_slice(&ARRAY.to_le_bytes());
    head[8..12].copy_from_slice(&(n as u32).to_le_bytes());
    head[12..16].copy_from_slice(&(n as u32).to_le_bytes());
    img.objs.insert(mgr + LIST, Obj { pool: RUN_HEAP, bytes: head });
    img.objs.insert(ARRAY, Obj { pool: RUN_HEAP, bytes: data });
}
