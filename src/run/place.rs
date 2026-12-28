//! When a hero is placed, defenders that prefer heroes and are targeting something else drop their target and pick
//! again in the same frame.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::birth::HERO;
use super::cmd::Commands;
use super::pass::team;
use crate::image::Image;
use crate::forced_drop::forced_drop;
use crate::mem::{ADDR_MASK, Mem, Ptr};
use crate::memory::{Memory, Overlay};
use crate::step::TARGET;
use crate::target_tests::{is_hero, prefers_heroes};

/// The plan deploys a hero (7731) in sub-step `m`.
pub fn hero_deployed(cmds: &Commands, m: u32) -> bool {
    cmds.places.iter().any(|c| c.sub == m && c.ct == HERO as i32)
}

fn combat_of(img: &Image, owner: Ptr) -> Option<Ptr> {
    let o = img.objs.get(&owner).filter(|o| o.bytes.len() >= 0x48)?;
    let c = u64::from_le_bytes(o.bytes[0x40..0x48].try_into().unwrap()) & ADDR_MASK;
    let back = img.objs.get(&c).filter(|b| b.bytes.len() >= 0x10)
        .map(|b| u64::from_le_bytes(b.bytes[8..16].try_into().unwrap()) & ADDR_MASK);
    (back == Some(owner)).then_some(c)
}

/// A combat that cannot be updated is left as it was.
pub fn placement_drops(img: &mut Image, overlay: &Overlay) {
    let defenders: Vec<Ptr> = img.objs.iter().filter(|(_, o)| o.pool == 0).map(|(a, _)| *a)
        .filter(|&a| team(img, a) == Some(1)).filter_map(|a| combat_of(img, a)).collect();
    for combat in defenders {
        let mut env = BattleEnv::new(Memory::new(img, overlay, None));
        let r = env.attempt(|c| {
            if !prefers_heroes(c, combat)? {
                return Ok(());
            }
            let t = c.ptr(combat, TARGET, "target")?;
            if t == 0 || is_hero(c, t)? {
                return Ok(());
            }
            forced_drop(c, combat, -1, false, false)
        });
        let writes = std::mem::take(&mut env.m.writes);
        drop(env);
        if r.is_ok() {
            for (a, b) in writes {
                img.poke(a & !SHADOW, b);
            }
        }
    }
}
