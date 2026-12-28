//! One frame of battle: the player commands, the sub-step, then the units and objects born in it.
use super::alloc::BirthAlloc;
use super::birth::run_places;
use super::cmd::{CmdBirths, Commands, run_commands};
use super::dash::seed_dash_lists;
use super::hut::HutTrack;
use super::battle_log::{LogTrack, run_log};
use super::pierce::seed_hit_lists;
use super::place::placement_drops;
use super::reveal::build_reveal;
use super::step::{Births, advance};
use super::summon::build_summons;
use super::team::seed_team_list;
use super::groups::Groups;
use super::kill_order::build_casts_deaths;
use super::pass::Owned;
use super::tally::Tally;
use crate::image::Image;
use crate::memory::Overlay;
use crate::walk_map::follow_walls;
use crate::setup::alloc::{Alloc, Statics};

/// What a run carries from frame to frame.
pub(super) struct Carried<'a> {
    pub img: &'a mut Image,
    pub groups: &'a mut Groups,
    pub tally: &'a mut Tally,
    pub log: &'a mut LogTrack,
    pub huts: &'a mut HutTrack,
}

/// The battle's fixed inputs.
pub(super) struct Fixed<'a> {
    pub cmds: &'a Commands,
    pub overlay: &'a Overlay,
    pub owned: &'a Owned,
}

/// The lists a run keeps itself, laid into its start image.
pub(super) fn seed_lists(img: &mut Image, overlay: &Overlay) {
    seed_hit_lists(img, overlay);
    seed_team_list(img);
    seed_dash_lists(img, overlay);
}

/// Returns the objects built in the frame. `reveal`: the allocator and static data of the 7080 objects; `placed`: an
/// attacking hero joins in this frame.
pub(super) fn run_frame(r: Carried, m: u32, f: &Fixed, al: &dyn BirthAlloc, reveal: (&dyn Alloc, &dyn Statics),
                        placed: bool) -> Vec<u64> {
    let Carried { img, groups, tally, log, huts } = r;
    let (cmds, overlay) = (f.cmds, f.overlay);
    let mut born = Vec::new();
    born.extend(build_reveal(img, m, &cmds.reveal_objs, reveal.0, reveal.1, overlay, tally));
    if cmds.reveal_objs.iter().any(|c| c.0 == m) {
        huts.re_home(img, al, overlay, tally);
        super::guardian::re_lay(img, overlay, tally);
    }
    born.extend(run_places(img, m, cmds, al, overlay, tally));
    born.extend(run_commands(img, m, cmds, overlay, tally, CmdBirths { al }));
    run_log(img, m, &cmds.log, al, overlay, log, tally);
    if placed {
        placement_drops(img, overlay);
    }
    let bb = Births { al, cc: &cmds.cc, troops: &cmds.troops, payload: &cmds.payload, born: &mut born, huts };
    let (casts, summons) = advance(img, groups, m, overlay, f.owned, tally, bb);
    born.extend(build_casts_deaths(img, casts, al, overlay, tally));
    born.extend(build_summons(img, summons, al, overlay, tally));
    follow_walls(img, overlay);
    born
}
