//! Updates the movement of every character that moved this sub-step, after combat and hitpoints.
use super::env::BattleEnv;
use super::env_move::lay_paths;
use super::env_plan::keep_move_rngs;
use super::pass::{Entry, Step};
use super::tally::Tally;
use crate::image::Image;
use crate::mem::{ADDR_MASK, Ptr};
use crate::move_tick::movement_tick;
use crate::memory::{Memory, data_ctx};
use crate::fast_hash::FastSet as HashSet;

pub fn run_movers(s: &Step, img: &mut Image, movers: &[Entry], ran: &HashSet<Ptr>, tally: &mut Tally) {
    for e in movers.iter().filter(|e| ran.contains(&e.combat)) {
        let combat = img.objs.get(&e.owner).filter(|o| o.bytes.len() >= 0x48)
            .map_or(0, |o| u64::from_le_bytes(o.bytes[0x40..0x48].try_into().unwrap()) & ADDR_MASK);
        let mut env = BattleEnv::new(Memory::new(img, s.overlay, data_ctx(img, combat)));
        env.free_run = true;
        env.hp_t = Some(s.img_t);
        env.t1 = Some(s.t1);
        let r = movement_tick(&mut env, e.combat);
        let (writes, fb) = (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.fallbacks));
        let laid = std::mem::take(&mut env.laid);
        let rngs = std::mem::take(&mut env.move_rngs);
        drop(env);
        tally.fallbacks(&fb);
        match r {
            Ok(()) => {
                tally.tick("movement tick, whole");
                lay_paths(img, laid);
                keep_move_rngs(img, rngs);
                for p in writes.patches() {
                    img.lay(&p);
                }
            }
            Err(m) => {
                tally.tick("movement tick: missing input");
                tally.abort(&m.0);
            }
        }
    }
}
