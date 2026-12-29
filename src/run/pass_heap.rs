//! What the 3b pass stored outside every image object: heap buffers and the hit words under SHADOW (env_hit.rs). Each
//! combat tick runs on it and leaves its own stores there, or lands them in the image.
use super::env_hit::SHADOW;
use super::env_shot::add_births;
use super::env_slow::apply_slows;
use super::env_spell::build_into;
use super::alloc::BirthAlloc;
use super::recall::hand_over;
use super::sub::SubOut;
use super::tally::Tally;
use crate::image::Image;
use crate::hit_spell::HitCast;
use crate::mem::Ptr;
use crate::memory::Overlay;
use crate::writes::{Mark, Patch, Writes};

pub struct PassHeap {
    pub bytes: Writes,
    /// the characters the pass killed so far, in order
    pub kills: Vec<Ptr>,
    /// the image's `Objs::joined` when `held` was looked up (None: again)
    joined: Option<u64>,
    /// bytes whose address an object born later in the pass holds: every landing lays them again
    held: Vec<(u64, u8)>,
}

impl PassHeap {
    /// The stage's `writes` land in `img`; what no object holds starts the heap.
    pub fn new(img: &mut Image, writes: &Writes) -> Self {
        let mut heap = PassHeap { bytes: Writes::default(), kills: Vec::new(), joined: Some(img.objs.joined()), held: Vec::new() };
        for p in writes.patches() {
            heap.store(img, p);
        }
        heap
    }

    /// `Image::lay` masks the SHADOW bit: hit words must stay
    /// in the heap for `apply_hits`.
    fn store(&mut self, img: &mut Image, mut p: Patch) {
        let landed = if p.at & SHADOW == 0 { img.lay(&p) } else { 0 };
        p.mask &= !landed;
        if p.mask != 0 {
            self.bytes.lay(&p);
        }
    }

    /// Lends the heap to a tick as its writes.
    pub fn lend(&mut self, to: &mut Writes) -> Mark {
        *to = std::mem::take(&mut self.bytes);
        to.begin()
    }

    /// Takes the heap back as it was lent; returns the tick's own stores.
    pub fn take_back(&mut self, from: &mut Writes, m: Mark) -> Vec<Patch> {
        self.bytes = std::mem::take(from);
        self.bytes.take_touched(m)
    }

    /// A tick's stores into the image or the heap.
    pub fn land(&mut self, img: &mut Image, stores: Vec<Patch>) {
        if self.joined != Some(img.objs.joined()) {
            self.joined = Some(img.objs.joined());
            self.held.clear();
            for p in self.bytes.patches().filter(|p| p.at & SHADOW == 0 && img.objs.touches(p.at, 64)) {
                let at = p.offsets().map(|i| (p.at + i as u64, p.bytes[i]));
                self.held.extend(at.filter(|(a, _)| img.objs.holding(*a).is_some()));
            }
        }
        for &(a, b) in &self.held {
            img.poke(a, b);
        }
        for p in stores {
            self.store(img, p);
        }
    }
}

/// Builds the spells cast by one combat at once, so that later combats see their effects.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_in_pass(img: &mut Image, t: &Image, heap: &mut PassHeap, casts: Vec<HitCast>,
                            al: &dyn BirthAlloc, overlay: &Overlay, tally: &mut Tally) -> Vec<Ptr> {
    let mut out = SubOut { writes: std::mem::take(&mut heap.bytes), kills: std::mem::take(&mut heap.kills), ..Default::default() };
    heap.joined = None;
    let born = build_into(img, Some((t, &mut out)), casts, al, overlay, tally);
    for (a, b) in out.writes {
        if a & SHADOW != 0 || !img.poke(a, b) {
            heap.bytes.insert(a, b);
        }
    }
    heap.kills = out.kills;
    add_births(img, out.born);
    hand_over(img, out.recalls);
    apply_slows(img, out.slows);
    born
}
