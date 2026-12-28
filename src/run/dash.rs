//! Rebuilds the unrecorded hit lists of penetrating dashes already in flight when a window is loaded, and reserves
//! empty ones for dashes not yet started.
use super::env::BattleEnv;
use super::env_shot::add_hit_list;
use crate::ability::data_has_property;
use crate::image::Image;
use crate::dash_scan::{HIT_LIST, hit_before};
use crate::mem::{Mem, Ptr, R};
use crate::memory::{Memory, Overlay};

const ABILITY: u8 = 38;

fn rebuild(env: &mut BattleEnv, img: &Image, ab: Ptr) -> R<Option<(u32, Option<Vec<Ptr>>)>> {
    let list = env.ptr(ab, HIT_LIST, "ability+0xb8 hit list")?;
    if img.holding(list).is_some() {
        return Ok(None);
    }
    let owner = env.ptr(ab, 0x38, "ability+0x38 owner")?;
    if list == 0 {
        let data = env.ptr(ab, 0x18, "ability+0x18 data")?;
        let dashes = data_has_property(env, data, 0x31)?;
        return Ok(if dashes { Some((env.i32(owner, 0x30, "obj+0x30 gid")? as u32, None)) } else { None });
    }
    let Some(members) = hit_before(env, ab)? else { return Ok(None) };
    Ok(Some((env.i32(owner, 0x30, "obj+0x30 gid")? as u32, Some(members))))
}

pub fn seed_dash_lists(img: &mut Image, overlay: &Overlay) {
    let abs: Vec<Ptr> = img.objs.iter().filter(|(_, o)| o.pool == ABILITY && o.bytes.len() > 0xc0).map(|(a, _)| *a).collect();
    let lists: Vec<(Ptr, u32, Option<Vec<Ptr>>)> = {
        let mut env = BattleEnv::new(Memory::new(img, overlay, None));
        env.hp_t = Some(img);
        abs.into_iter().filter_map(|a| rebuild(&mut env, img, a).ok().flatten().map(|(g, m)| (a, g, m))).collect()
    };
    for (ab, gid, members) in lists {
        let list = add_hit_list(img, gid, members.as_deref().unwrap_or(&[]));
        if members.is_none() {
            continue;
        }
        if let Some(o) = img.objs.get_mut(&ab) {
            o.bytes[HIT_LIST as usize..HIT_LIST as usize + 8].copy_from_slice(&list.to_le_bytes());
        }
    }
}
