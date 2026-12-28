//! Records a battle by object id, listing what changed and what left on each logic sub-step, for comparison from
//! outside.
use crate::image::{Image, Obj};
use crate::mem::ADDR_MASK;
use crate::setup::level::GAME_MODE;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// x, y, HP x100, target GlobalID, shots, then combat +0x118, +0x140, +0x1a8 (wind, cooldown, retarget clock)
pub const FIELDS: [&str; 8] = ["x", "y", "hp", "target", "shots", "wind", "cooldown", "retarget"];
type Row = [i64; 8];
const COMBAT: [usize; 4] = [0x110, 0x118, 0x140, 0x1a8];
const NONE: i64 = -1;

#[derive(Default)]
pub struct Trace {
    last: BTreeMap<u32, Row>,
    steps: Vec<Value>,
    /// the sub-step the battle ended in
    end: Option<u32>,
}

fn i32_at(o: &Obj, at: usize) -> i64 {
    o.bytes.get(at..at + 4).map_or(NONE, |b| i32::from_le_bytes(b.try_into().unwrap()) as i64)
}

fn ptr(o: &Obj, at: usize) -> u64 {
    o.bytes.get(at..at + 8).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap()) & ADDR_MASK)
}

fn row(img: &Image, o: &Obj) -> Row {
    let mut r = [NONE; 8];
    (r[0], r[1]) = (i32_at(o, 0x20), i32_at(o, 0x24));
    r[2] = img.objs.get(&ptr(o, 0x48)).map_or(NONE, |h| i32_at(h, 0x20));
    if o.bytes.get(0x34).is_some_and(|b| b & 2 != 0) {
        if let Some(c) = img.objs.get(&ptr(o, 0x40)) {
            r[3] = img.objs.get(&ptr(c, 0x28)).map_or(0, |t| i32_at(t, 0x30));
            for (k, at) in COMBAT.iter().enumerate() {
                r[4 + k] = i32_at(c, *at);
            }
        }
    }
    r
}

impl Trace {
    /// After sub-step `m`.
    pub fn step(&mut self, m: u32, img: &Image) {
        // set when the battle is over
        if self.end.is_none() && img.objs.values().any(|o| o.pool == GAME_MODE && o.bytes.get(0xd).is_some_and(|b| *b != 0)) {
            self.end = Some(m);
        }
        if m & 3 != 0 {
            return;
        }
        let now: BTreeMap<u32, Row> = img.objs.values().filter(|o| matches!(o.pool, 0 | 3) && o.bytes.len() >= 0x50)
            .map(|o| (i32_at(o, 0x30) as u32, row(img, o))).collect();
        let changed: Vec<Value> = now.iter().filter(|(g, r)| self.last.get(g) != Some(r)).map(|(g, r)| json!([g, r])).collect();
        let gone: Vec<u32> = self.last.keys().filter(|g| !now.contains_key(g)).copied().collect();
        self.steps.push(json!([m, changed, gone]));
        self.last = now;
    }

    pub fn to_json(&self) -> Value {
        json!({"fields": FIELDS, "steps": self.steps, "end": self.end})
    }
}
