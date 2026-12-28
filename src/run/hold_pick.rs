//! The target pick a unit makes as it is created, before it joins the battle.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_move::lay_paths;
use crate::image::Image;
use crate::hit_spell::HitCast;
use crate::mem::{Ptr, R};
use crate::memory::{Memory, Overlay, data_ctx};
use crate::unborn_pick::unborn_pick;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
    /// a carried child, which does not re-plan its path
    Held,
    /// a unit that walks from its pick, so it re-plans its path
    Placed,
}

/// The pick on an env with the character's AttackerItemData context (the gather reads its projectile columns); a stop
/// keeps none of its writes. Its setTarget's abilities reset runs in full; returns the casts of that update
/// (env_spell.rs build_casts).
pub(super) fn hold_pick(img: &mut Image, overlay: &Overlay, combat: Ptr, pick: Pick) -> R<Vec<HitCast>> {
    let (writes, paths, casts) = {
        let mut env = BattleEnv::new(Memory::new(img, overlay, data_ctx(img, combat)));
        env.births = true;
        env.hit_casts = Some(Vec::new());
        // the reset's update reads hit words (heal pulse) at t: the placement image
        env.hp_t = Some(img);
        if pick == Pick::Placed {
            env.t1 = Some(img);
        }
        env.attempt(|e| unborn_pick(e, combat)).map(|()| {
            (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.laid), env.hit_casts.take().unwrap_or_default())
        })
    }?;
    writes.into_iter().filter(|(a, _)| a & SHADOW == 0).for_each(|(a, v)| {
        img.poke(a, v);
    });
    lay_paths(img, paths);
    Ok(casts)
}
