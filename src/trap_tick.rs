//! The per-sub-step trap update: fade when spent, trigger gate, spawn pulses, the hit clock and re-arm.
use super::clocks::game_object_tick;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::MoveCalls;
use crate::client_trig::sin1024;

const WIDTH: u64 = 0xb8;
const HEIGHT: u64 = 0xbc;
const NUM_SPAWNS: u64 = 0x1b8;
const SPAWN_LVL: u64 = 0x1c0;
const HIT_CNT: u64 = 0x218;
const HIT_DELAY: u64 = 0x21c;
const ACTION_MS: u64 = 0x284;
const SPAWN_GROUND: u64 = 0x298;
const SPAWN_AIR: u64 = 0x2a0;
const EVERY_MS: u64 = 0x2a8;
const INITIAL_MS: u64 = 0x2ac;
const FADE_MS: u64 = 0x2cc;
pub(super) const IS_FLYING: u64 = 0x230;
/// Spawn ring radius and snap window, in 1/512 tile.
const RING: i64 = 0x180;
const SNAP_WINDOW: i32 = 0x600;

/// A pulse: the spawned CharacterData's GlobalID, its level index and the trap's pulses left before the drop.
#[derive(Clone, Copy, Debug)]
pub struct Pulse {
    pub gid: u32,
    pub lvl: i32,
    pub left: i32,
}

/// The head's outcome: the gate passed, and the pulse it fired.
#[derive(Clone, Copy, Debug, Default)]
pub struct Head {
    pub open: bool,
    pub pulse: Option<Pulse>,
}

/// C's `v / 64` on a signed millisecond count.
fn ticks(ms: i32) -> i32 {
    (if ms < 0 { ms + 63 } else { ms }) >> 6
}

fn data(c: &mut impl Mem, trap: Ptr) -> R<Ptr> {
    c.ptr(trap, 0x18, "trap+0x18 data")
}

fn tdata(c: &mut impl Mem, d: Ptr, off: u64, what: &str) -> R<i32> {
    Ok(c.def_word(d, off, what)? as i32)
}

/// The part of the trap update before the pulse: fade, trigger gate and pulse countdown. The upgrade timer is not
/// handled.
pub fn trap_head(c: &mut impl Mem, trap: Ptr) -> R<Head> {
    game_object_tick(c, trap)?;
    if c.ptr(trap, 0x150, "trap+0x150 upgrade")? != 0 {
        return missing("unsupported trap upgrade timer (+0x150)");
    }
    let d = data(c, trap)?;
    let spent = c.u8(trap, 0x1e4, "trap+0x1e4 spent")? != 0;
    let fade = c.i32(trap, 0x130, "trap+0x130 fade")?;
    if spent && fade >= 0 {
        let cap = tdata(c, d, FADE_MS, "TrapData+0x2cc FadeTimeMS")?;
        c.set_i32(trap, 0x130, (fade + 64).min(cap), "trap+0x130 fade")?;
    }
    let trig = c.ptr(trap, 0x78, "trap+0x78 trigger")?;
    if trig == 0 || c.u8(trap, 0x35, "trap+0x35")? & 1 == 0 {
        return missing("trap without a trigger");
    }
    if c.u8(trig, 0x28, "trigger+0x28 latched")? == 0 || spent || c.u8(trap, 0x1e5, "trap+0x1e5 upgrading")? != 0 {
        return Ok(Head::default());
    }
    let left = c.i32(trap, 0x144, "trap+0x144 pulses left")?;
    let mut pulse = None;
    if left > 0 {
        let wait = c.i32(trap, 0x148, "trap+0x148 pulse wait")?;
        if wait == 0 {
            pulse = pulse_of(c, trap, d, left)?;
            let every = tdata(c, d, EVERY_MS, "TrapData+0x2a8 TimeBetweenSpawnsMs")?;
            c.set_i32(trap, 0x144, left - 1, "trap+0x144 pulses left")?;
            c.set_i32(trap, 0x148, ticks(every), "trap+0x148 pulse wait")?;
        } else {
            c.set_i32(trap, 0x148, wait - 1, "trap+0x148 pulse wait")?;
        }
    }
    Ok(Head { open: true, pulse })
}

/// Spawns `SpawnedCharAir` or `SpawnedCharGround` depending on the trap's mode, at `SpawnLvl` for its level.
pub fn pulse_of(c: &mut impl Mem, trap: Ptr, d: Ptr, left: i32) -> R<Option<Pulse>> {
    let level = c.ptr(trap, 8, "obj+0x8 level")?;
    let at = if c.i32(trap, 0x2c, "obj+0x2c village")? == 1 { 0x3c4 } else { 0x3bc };
    let mode = c.i32(level, at, "level mode index")?;
    let alt = c.u8(trap, 0x1c8 + mode.max(0) as u64, "trap+0x1c8 alt mode")? != 0;
    let gid = if alt { tdata(c, d, SPAWN_AIR, "TrapData+0x2a0 SpawnedCharAir")? }
              else { tdata(c, d, SPAWN_GROUND, "TrapData+0x298 SpawnedCharGround")? };
    if gid == 0 {
        return Ok(None);
    }
    let tl = c.i32(trap, 0x140, "trap+0x140 level")?;
    let lvl = c.level_word(d, SPAWN_LVL, tl, "TrapData+0x1c0 SpawnLvl")? as i32;
    Ok(Some(Pulse { gid: gid as u32, lvl, left }))
}

pub(crate) fn centre(c: &mut impl Mem, trap: Ptr) -> R<(i32, i32)> {
    let d = data(c, trap)?;
    let (w, h) = (tdata(c, d, WIDTH, "TrapData+0xb8 Width")?, tdata(c, d, HEIGHT, "TrapData+0xbc Height")?);
    Ok((c.i32(trap, 0x20, "obj+0x20 x")? + (w << 8), c.i32(trap, 0x24, "obj+0x24 y")? + (h << 8)))
}

/// Spot of the pulse with `left` pulses left, rotating 59° per pulse around the centre. A walker with no open subtile
/// nearby is not spawned.
pub fn pulse_spot(c: &mut impl MoveCalls, trap: Ptr, data: Ptr, left: i32) -> R<Option<(i32, i32)>> {
    let a = (59 * left).rem_euclid(360) as u32;
    let dx = (sin1024(a + 90) * RING / 1024) as i32;
    let dy = (sin1024(a) * RING / 1024) as i32;
    let (x, y) = centre(c, trap)?;
    if c.def_word(data, IS_FLYING, "CharacterData+0x230 IsFlying")? != 0 {
        return Ok(Some((x + dx, y + dy)));
    }
    snap_passable(c, x + dx, y + dy, SNAP_WINDOW)
}

/// The open subtile corner nearest (x, y) by Chebyshev distance within ±r.
pub fn snap_passable(c: &mut impl MoveCalls, x: i32, y: i32, r: i32) -> R<Option<(i32, i32)>> {
    let (w, h) = c.map_tiles()?;
    let mut best: Option<(u32, (i32, i32))> = None;
    for sx in (x - r) >> 8..=(x + r) >> 8 {
        for sy in (y - r) >> 8..=(y + r) >> 8 {
            if sx < 0 || sy < 0 || sx >> 1 >= w || sy >> 1 >= h || !c.passable(0, sx, sy)? {
                continue;
            }
            let d = (x - (sx << 8)).unsigned_abs().max((y - (sy << 8)).unsigned_abs());
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, (sx << 8, sy << 8)));
            }
        }
    }
    Ok(best.map(|b| b.1))
}

/// Advances the action delay and hit delay, and returns whether a hit is due.
pub fn trap_clock(c: &mut impl Mem, trap: Ptr) -> R<bool> {
    let d = data(c, trap)?;
    let mut since = c.i32(trap, 0x134, "trap+0x134 since trigger")?;
    if since >= 0 {
        since += 64;
        c.set_i32(trap, 0x134, since, "trap+0x134 since trigger")?;
    }
    let mut hit = c.i32(trap, 0x138, "trap+0x138 since hit")?;
    if hit >= 0 {
        hit += 64;
        c.set_i32(trap, 0x138, hit, "trap+0x138 since hit")?;
    }
    let delay = tdata(c, d, HIT_DELAY, "TrapData+0x21c HitDelayMS")?;
    if tdata(c, d, ACTION_MS, "TrapData+0x284 action ms")? < since {
        c.set_i32(trap, 0x134, -1, "trap+0x134 since trigger")?;
        c.set_i32(trap, 0x138, delay, "trap+0x138 since hit")?;
        return Ok(false);
    }
    Ok(hit > delay)
}

/// After `HitCnt` hits with no pulse left the trap is spent and its pulses re-arm.
pub fn trap_after_hit(c: &mut impl Mem, trap: Ptr) -> R<()> {
    let d = data(c, trap)?;
    c.set_i32(trap, 0x138, 0, "trap+0x138 since hit")?;
    let hits = c.i32(trap, 0x13c, "trap+0x13c hits")? + 1;
    c.set_i32(trap, 0x13c, hits, "trap+0x13c hits")?;
    if hits < tdata(c, d, HIT_CNT, "TrapData+0x218 HitCnt")? || c.i32(trap, 0x144, "trap+0x144 pulses left")? != 0 {
        return Ok(());
    }
    let tl = c.i32(trap, 0x140, "trap+0x140 level")?;
    let initial = tdata(c, d, INITIAL_MS, "TrapData+0x2ac SpawnInitialDelayMs")?;
    let n = c.level_word(d, NUM_SPAWNS, tl, "TrapData+0x1b8 NumSpawns")? as i32;
    c.set_i32(trap, 0x138, -1, "trap+0x138 since hit")?;
    c.set_i32(trap, 0x130, 1, "trap+0x130 fade")?;
    c.write(trap + 0x1e4, 1, 1, "trap+0x1e4 spent")?;
    c.set_i32(trap, 0x144, n, "trap+0x144 pulses left")?;
    c.set_i32(trap, 0x148, ticks(initial), "trap+0x148 pulse wait")
}
