//! What a battle counts as it runs: stops (stages that met a missing input), fallbacks and outcomes.
use crate::char_ctor::HeapWords;
use crate::image::Image;
use crate::mem::Ptr;
use std::collections::BTreeMap;

/// Fallbacks that give the exact result by another route.
const HARMLESS: [&str; 2] = ["path search A* <- rebuilt tile map", "battle-end tail <- the sub-step's end"];

#[derive(Clone, Default)]
pub struct Tally {
    pub ticks: BTreeMap<String, u64>,
    pub fallbacks: BTreeMap<String, u64>,
    stopped: BTreeMap<String, u64>,
}

pub(super) fn bytes(img: &Image, a: u64, n: u64) -> Option<Vec<u8>> {
    let (base, _, b) = img.holding(a)?;
    let o = usize::try_from(a - base).ok()?;
    b.get(o..o + n as usize).map(|s| s.to_vec())
}

pub(super) fn data_gid(img: &Image, owner: Ptr) -> u32 {
    img.word(owner + 0x18).and_then(|d| img.defs.gid_at(d & crate::mem::ADDR_MASK)).unwrap_or(0)
}

impl Tally {
    pub fn tick(&mut self, what: &str) {
        match self.ticks.get_mut(what) {
            Some(n) => *n += 1,
            None => {
                self.ticks.insert(what.into(), 1);
            }
        }
    }

    pub fn fallbacks(&mut self, fb: &[String]) {
        for f in fb {
            // a skipped strike keeps its cause, numbers folded
            let k = if f.contains(" skipped: ") {
                f.chars().map(|ch| if ch.is_ascii_digit() { 'N' } else { ch }).collect()
            } else {
                f.split(": ").next().unwrap_or(f).to_string()
            };
            *self.fallbacks.entry(k).or_default() += 1;
        }
    }

    pub fn abort(&mut self, reason: &str) {
        // decimal numbers (gids, draw sizes) out of the key so one input is one row
        let key: Vec<&str> = reason.split(' ').map(|w| if w.trim_end_matches([',', ')']).parse::<i64>().is_ok() { "N" } else { w }).collect();
        *self.stopped.entry(key.join(" ")).or_default() += 1;
    }

    /// `abort` for work without an entry of the pass (a bunker's release that failed): tallied, and a stop.
    pub fn lost(&mut self, what: &str, reason: &str) {
        self.tick(&format!("{what}: {reason}"));
        *self.stopped.entry(format!("{what}: {reason}")).or_default() += 1;
    }

    /// Every stop of the battle with its count.
    pub fn stops(&self) -> BTreeMap<String, u64> {
        let mut causes = self.stopped.clone();
        // a fallback skipped part of a stage or guessed an input
        for (k, n) in self.fallbacks.iter().filter(|(k, _)| !HARMLESS.contains(&k.as_str())) {
            *causes.entry(format!("swallowed: {k}")).or_default() += n;
        }
        causes
    }
}
