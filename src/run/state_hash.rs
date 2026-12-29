//! A digest of the whole state, taken at intervals, used to check that two runs of a battle are identical and to find
//! where they diverge.
use crate::image::{Image, Obj};
use crate::setup::level::AVATAR;

const EVERY: u32 = 64;
const K: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Clone, Default)]
pub struct StateHash {
    run: u64,
    /// (sub-step, digest)
    marks: Vec<(u32, u64)>,
}

fn mix(h: u64, v: u64) -> u64 {
    (h.rotate_left(5) ^ v).wrapping_mul(K)
}

fn object(key: u64, o: &Obj) -> u64 {
    let (words, rest) = o.bytes.as_chunks::<8>();
    let mut h = mix(mix(key, o.pool as u64), o.bytes.len() as u64);
    h = words.iter().fold(h, |h, w| mix(h, u64::from_le_bytes(*w)));
    rest.iter().fold(h, |h, b| mix(h, *b as u64))
}

/// Objects in address order; synthetic records as a sum, their map has no order. The avatar's variables (setup
/// level.rs AVATAR) are left out: document input no step writes.
fn objects(img: &Image) -> u64 {
    let h = img.objs.iter().filter(|(_, o)| o.pool != AVATAR).fold(0, |h, (a, o)| mix(h, object(*a, o)));
    mix(h, img.synth.iter().fold(0u64, |h, (a, o)| h.wrapping_add(object(*a, o))))
}

fn walls(img: &Image) -> u64 {
    img.wall_costs.iter().fold(0, |h, (a, w)| {
        let state = w.map_or(u64::MAX, |w| (w.hp as u32 as u64) << 2 | (w.selected as u64) << 1 | w.jumped as u64);
        mix(mix(mix(h, *a), state), w.map_or(0, |w| w.cost as u64))
    })
}

fn statics(img: &Image) -> u64 {
    img.defs.iter().fold(0, |h, (a, d)| d.iter().fold(mix(h, *a), |h, b| mix(h, *b as u64)))
}

impl StateHash {
    /// After sub-step `m`.
    pub fn step(&mut self, m: u32, img: &Image) {
        self.run = mix(mix(self.run, objects(img)), walls(img));
        if m % EVERY == 0 {
            self.run = mix(self.run, statics(img));
            self.marks.push((m, self.run));
        }
    }

    /// (sub-step, digest) of every mark and of the last sub-step `m`.
    pub fn finish(mut self, m: u32) -> Vec<(u32, String)> {
        self.marks.push((m, self.run));
        self.marks.into_iter().map(|(m, h)| (m, format!("{h:016x}"))).collect()
    }
}
