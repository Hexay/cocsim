//! Rebuilds which targets each piercing projectile already hit, for projectiles that were in flight when the run
//! started.
use super::env::BattleEnv;
use super::env_shot::add_hit_list;
use crate::image::Image;
use crate::mem::{Mem, Ptr, R};
use crate::memory::{Memory, Overlay};
use crate::pierce::hit_before;

const PROJECTILE: u8 = 1;
const HIT_LIST: usize = 0x290;

fn rebuild(env: &mut BattleEnv, img: &Image, p: Ptr) -> R<Option<(u32, Vec<Ptr>)>> {
    if env.u8(p, 0x281, "proj+0x281 pierce")? == 0 {
        return Ok(None);
    }
    let list = env.ptr(p, HIT_LIST as u64, "proj+0x290 hit-once list")?;
    if list == 0 || img.holding(list).is_some() {
        return Ok(None);
    }
    Ok(Some((env.i32(p, 0x30, "obj+0x30 gid")? as u32, hit_before(env, p)?)))
}

pub fn seed_hit_lists(img: &mut Image, overlay: &Overlay) {
    let ps: Vec<Ptr> = img.objs.iter().filter(|(_, o)| o.pool == PROJECTILE).map(|(a, _)| *a).collect();
    let lists: Vec<(Ptr, u32, Vec<Ptr>)> = {
        let mut env = BattleEnv::new(Memory::new(img, overlay, None));
        env.hp_t = Some(img);
        ps.into_iter().filter_map(|p| rebuild(&mut env, img, p).ok().flatten().map(|(g, m)| (p, g, m))).collect()
    };
    for (p, gid, members) in lists {
        let list = add_hit_list(img, gid, &members);
        if let Some(o) = img.objs.get_mut(&p) {
            o.bytes[HIT_LIST..HIT_LIST + 8].copy_from_slice(&list.to_le_bytes());
        }
    }
}
