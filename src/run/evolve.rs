//! Builds the new unit that a character turns into when it evolves, such as the Druid's Bear.
use super::alloc::BirthAlloc;
use super::birth::{def_gid, stage};
use super::death::child;
use super::tally::Tally;
use crate::image::Image;
use crate::death_spawn::evolve;
use crate::mem::Ptr;
use crate::memory::Overlay;
use std::collections::HashMap;

pub(super) fn evolve_children(img: &mut Image, evolved: &[Ptr], overlay: &Overlay, al: &dyn BirthAlloc,
                              tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    for &ch in evolved {
        let datas: HashMap<u32, Ptr> = img.defs.keys().filter_map(|&a| def_gid(img, a).map(|g| (g, a))).collect();
        let mut kids = Vec::new();
        if let Err(e) = stage(img, overlay, |c| c.attempt(|c| evolve(c, ch, &datas)).map(|k| kids = k)) {
            tally.tick(&format!("evolve: {}", e.0));
            continue;
        }
        for k in &kids {
            child(img, overlay, al, ch, k, "evolve", tally, &mut born);
        }
    }
    born
}
