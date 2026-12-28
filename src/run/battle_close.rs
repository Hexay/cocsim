//! Ends the battle in the frame of sub-step `m`, after its level tick.
use super::battle_over::game_mode;
use super::alloc::BirthAlloc;
use super::birth::{level_mgr, stage};
use super::cmd::{CmdBirths, Commands, HERO, run_ability};
use super::pass::order;
use super::tally::{Tally, data_gid};
use crate::battle_close::{battle_time, combat_close, log_time};
use crate::mem::{Mem, Ptr};
use crate::memory::Overlay;
use crate::image::Image;

/// Returns the objects a hero's command built.
#[allow(clippy::too_many_arguments)]
pub(super) fn close(img: &mut Image, overlay: &Overlay, m: u32, cmds: &Commands, al: &dyn BirthAlloc, tally: &mut Tally) -> Vec<Ptr> {
    let (Some((level, _)), Some(gm)) = (level_mgr(img), game_mode(img)) else { return Vec::new() };
    let timed = stage(img, overlay, |c| {
        let secs = battle_time(c, gm, level, m as i32 - 1)?;
        let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
        log_time(c, log, secs)
    });
    if let Err(e) = timed {
        tally.tick(&format!("battle end time: {}", e.0));
    }
    let mut born = Vec::new();
    for e in order(img) {
        if e.pool == 0 && data_gid(img, e.owner) / 1_000_000 == HERO {
            let mut bb = CmdBirths { al };
            born.extend(run_ability(img, &e, true, cmds, overlay, tally, &mut bb));
        }
        if let Err(err) = stage(img, overlay, |c| combat_close(c, e.combat)) {
            tally.tick(&format!("battle end combat: {}", err.0));
        }
    }
    img.poke(gm + 0xc, 1);
    img.poke(gm + 0xd, 1);
    born
}
