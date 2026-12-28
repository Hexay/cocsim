//! Reflect abilities and their cooldowns: which attackers each has already reflected at, and when.
use super::env_shot::RUN_HEAP;
use crate::ability::data_has_property;
use crate::image::{Image, Obj};
use crate::shot_object::run_reflect_table;
use crate::mem::{Mem, Ptr};
use crate::memory::{Memory, Overlay};

const ABILITY: u8 = 38;

/// A table for each newborn (`born`) reflecting ability without one, at its owner's run address (the activation
/// links it, ability_activate.rs `hit_records`).
pub fn reserve_tables(img: &mut Image, overlay: &Overlay, born: &[Ptr]) {
    let owners: Vec<u32> = {
        let mut m = Memory::new(img, overlay, None);
        born.iter().filter(|a| img.objs.get(a).is_some_and(|o| o.pool == ABILITY && o.bytes.len() >= 0xc8))
            .filter_map(|&ab| {
                let d = m.ptr(ab, 0x18, "ability+0x18 data").ok()?;
                let reflects = data_has_property(&mut m, d, 0x16).ok()?;
                let owner = m.ptr(ab, 0x38, "ability+0x38 owner").ok()?;
                (reflects && m.ptr(ab, 0xc0, "ability+0xc0").ok()? == 0)
                    .then(|| m.i32(owner, 0x30, "obj+0x30 gid").ok().map(|g| g as u32)).flatten()
            }).collect()
    };
    for gid in owners {
        img.objs.get_or_insert_with(run_reflect_table(gid), ||Obj { pool: RUN_HEAP, bytes: vec![0; 0xc0] });
    }
}
