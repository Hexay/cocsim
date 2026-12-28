//! Projectiles created while projectiles are being updated, such as reflected shots, take their first step in the same
//! sub-step.
use super::env::BattleEnv;
use super::env_shot::next_gid;
use super::tally::Tally;
use crate::mem::{Mem, Ptr, R};
use crate::projectile::projectile_step;
use crate::shot_object::{NEW_HIT_LIST, RUN_LIST_STRIDE, SIZE, run_hit_list};

/// Above the run's own heap ranges; never an image object.
const SCRATCH: u64 = 0x7d_0000_0000_0000;
const HIT_LIST: usize = 0x290;

/// The empty hit-once list of `env_shot.rs add_run_list`, in the write map.
fn lay_list(env: &mut BattleEnv, list: Ptr) {
    (0..RUN_LIST_STRIDE).for_each(|i| {
        env.m.writes.insert(list + i, 0);
    });
    for (off, v) in [(0, list + 0x10), (8, 8)] {
        v.to_le_bytes().iter().enumerate().for_each(|(i, &x)| {
            env.m.writes.insert(list + off + i as u64, x);
        });
    }
}

fn members(env: &mut BattleEnv, list: Ptr) -> R<Vec<Ptr>> {
    env.ptr_list(list, 0, 0xc, "hit-once list")
}

pub fn first_steps(env: &mut BattleEnv, tally: &mut Tally) {
    let mut born = std::mem::take(&mut env.born);
    let gid = next_gid(env.m.img);
    for (n, b) in born.iter_mut().enumerate() {
        let list = run_hit_list(gid.wrapping_add(n as u32));
        let pierces = b[HIT_LIST..HIT_LIST + 8] == NEW_HIT_LIST.to_le_bytes();
        for (i, &x) in b.iter().enumerate() {
            env.m.writes.insert(SCRATCH + i as u64, x);
        }
        if pierces {
            lay_list(env, list);
            list.to_le_bytes().iter().enumerate().for_each(|(i, &x)| {
                env.m.writes.insert(SCRATCH + (HIT_LIST + i) as u64, x);
            });
        }
        match env.attempt(|c| projectile_step(c, SCRATCH)) {
            Ok(()) => {
                (0..SIZE).for_each(|i| b[i] = env.m.writes.get(SCRATCH + i as u64).expect("laid above"));
                if pierces {
                    b[HIT_LIST..HIT_LIST + 8].copy_from_slice(&NEW_HIT_LIST.to_le_bytes());
                    let hit = members(env, list).unwrap_or_default();
                    b.extend(hit.iter().flat_map(|p| p.to_le_bytes()));
                }
            }
            Err(m) => tally.tick(&format!("2d newborn projectile step stopped: {}", m.0)),
        }
        let scratch = (0..SIZE as u64).map(|i| SCRATCH + i);
        scratch.chain(if pierces { list..list + RUN_LIST_STRIDE } else { 0..0 }).for_each(|a| {
            env.m.writes.remove(a);
        });
    }
    born.append(&mut env.born);
    env.born = born;
}
