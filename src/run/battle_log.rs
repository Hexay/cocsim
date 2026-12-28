//! The battle log entries written by attack commands: housing deployed, units used and the battle start time, which
//! gates activation delays and sleeping defenses. Some statistics are not written.
use super::alloc::BirthAlloc;
use super::birth::level_mgr;
use super::tally::{Tally, bytes};
use crate::image::Image;
use crate::leap::DATA_HOUSING;
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::Overlay;
use std::collections::{HashMap, HashSet};

/// A command that writes the battle log: its sub-step, kind, data GlobalID and level index.
#[derive(Clone, Copy, Debug)]
pub struct LogCmd {
    pub sub: u32,
    pub kind: LogKind,
    pub data: u32,
    pub lvl: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LogKind {
    Deploy,
    Spell,
    CcSpell,
    Hero,
    CcTroop,
}

impl LogKind {
    pub fn from_code(k: i64) -> Option<LogKind> {
        [LogKind::Deploy, LogKind::Spell, LogKind::CcSpell, LogKind::Hero, LogKind::CcTroop].get(k as usize).copied()
    }

    /// (housing multiplier globals offset, adds to +0x224 too, lists as (offset, keyed by level too)).
    fn writes(self) -> (u64, bool, &'static [(u64, bool)]) {
        match self {
            LogKind::Deploy => (0x378, true, &[(0x30, false), (0x70, false)]),
            LogKind::Hero => (0x380, true, &[(0x30, false), (0x70, false)]),
            LogKind::Spell => (0x37c, false, &[(0x40, false), (0x70, false)]),
            LogKind::CcSpell => (0x37c, false, &[(0x90, true)]),
            LogKind::CcTroop => (0x384, true, &[(0x80, true)]),
        }
    }
}

/// Non-zero once anything is deployed.
const COUNTS: [u64; 4] = [0x3c, 0x4c, 0x8c, 0x9c];
const START: u64 = 0x200;
const SIEGE_ENTRY: u64 = 0x2b0;

/// The list keys the run has added, per list offset.
#[derive(Clone, Default)]
pub struct LogTrack {
    keys: HashMap<u64, HashSet<(u32, i32)>>,
}

fn rd32(img: &Image, a: u64) -> Option<i32> {
    bytes(img, a, 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}

fn rd64(img: &Image, a: u64) -> Option<u64> {
    bytes(img, a, 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()))
}

fn wr(img: &mut Image, a: u64, b: &[u8]) {
    for (i, v) in b.iter().enumerate() {
        img.poke(a + i as u64, *v);
    }
}

fn battle_log(img: &Image) -> Option<(Ptr, Ptr)> {
    let (level, _) = level_mgr(img)?;
    let log = rd64(img, level + 0x40)? & ADDR_MASK;
    (log != 0 && img.objs.contains_key(&log)).then_some((level, log))
}

fn housing(overlay: &Overlay, gid: u32, lvl: i32) -> Option<i32> {
    let col = overlay.data.get(&gid)?.get(&DATA_HOUSING)?;
    col.get((lvl.max(0) as usize).min(col.len().checked_sub(1)?)).map(|v| *v as i32)
}

/// Appends `key` to the list unless already there, growing a full buffer.
fn add_entry(img: &mut Image, al: &dyn BirthAlloc, log: Ptr, off: u64, key: (u32, i32), track: &mut LogTrack) {
    if !track.keys.entry(off).or_default().insert(key) {
        return;
    }
    let (Some(cap), Some(n)) = (rd32(img, log + off + 8), rd32(img, log + off + 0xc)) else { return };
    if n == cap {
        wr(img, log + off + 8, &(if n == 0 { 5 } else { 2 * n }).to_le_bytes());
        if let Some(buf) = al.word(log + off) {
            wr(img, log + off, &buf.to_le_bytes());
        }
    }
    wr(img, log + off + 0xc, &(n + 1).to_le_bytes());
}

/// The battle log writes of the commands of sub-step `m`, then the driver's stamp of `m`.
pub(super) fn run_log(img: &mut Image, m: u32, cmds: &[LogCmd], al: &dyn BirthAlloc, overlay: &Overlay,
                      track: &mut LogTrack, tally: &mut Tally) {
    let Some((level, log)) = battle_log(img) else { return };
    for cmd in cmds.iter().filter(|c| c.sub == m) {
        let (mult, both, lists) = cmd.kind.writes();
        let (Some(h), Some(&k)) = (housing(overlay, cmd.data, cmd.lvl), overlay.globals.get(&mult)) else {
            tally.lost(&format!("battle log {:?}", cmd.kind), "no housing / multiplier");
            continue;
        };
        let add = h.wrapping_mul(k as i32) / 100;
        for off in if both { &[0x220u64, 0x224][..] } else { &[0x220u64][..] } {
            let v = rd32(img, log + off).unwrap_or(0).wrapping_add(add);
            wr(img, log + off, &v.to_le_bytes());
        }
        for &(off, by_level) in lists {
            add_entry(img, al, log, off, (cmd.data, if by_level { cmd.lvl } else { 0 }), track);
        }
        if cmd.kind == LogKind::CcTroop && rd64(img, log + SIEGE_ENTRY) == Some(0) {
            if let Some(p) = al.word(log + SIEGE_ENTRY) {
                wr(img, log + SIEGE_ENTRY, &p.to_le_bytes());
            }
        }
        tally.tick(&format!("battle log {:?}", cmd.kind));
    }
    let deployed = COUNTS.iter().any(|&o| rd32(img, log + o).is_some_and(|n| n >= 1));
    if deployed && rd32(img, log + START) == Some(-1) {
        // the driver counts the sub-step (+0x248 += 1) before the stamp; the run's counter moves in `advance`
        let n = rd32(img, level + 0x248).unwrap_or(0).wrapping_add(1);
        wr(img, log + START, &n.wrapping_mul(16).to_le_bytes());
    }
}
