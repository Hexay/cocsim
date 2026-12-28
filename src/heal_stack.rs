//! Stacked healing from several healers: up to 8 sources ordered by heal size, each healing less by its rank.
use super::hit::HitCalls;
use super::mem::R;
use super::mem::Ptr;

const TIMER: u64 = 0xa0;
const GID: u64 = 0xc0;
const AMT: u64 = 0xe0;
/// overlay.py HEAL_STACK_BASE: count, then the percentages
const PCT_BASE: u64 = 0x20000;

fn get(c: &mut impl HitCalls, hp: Ptr, base: u64, i: usize) -> R<i32> {
    Ok(c.hp_read(hp, base + 4 * i as u64, 4, "hp heal stack slot")? as u32 as i32)
}

fn put(c: &mut impl HitCalls, hp: Ptr, base: u64, i: usize, v: i32) -> R<()> {
    c.hp_write(hp, base + 4 * i as u64, 4, v as u32 as u64, "hp heal stack slot")
}

/// The scaled heal (`dmg` < 0) of source `gid`.
pub fn heal_stack(c: &mut impl HitCalls, hp: Ptr, dmg: i32, gid: i32) -> R<i32> {
    let (mut found, mut ins, mut free) = (None, None, None);
    for i in 0..8 {
        if get(c, hp, GID, i)? == gid {
            found = Some(i);
            put(c, hp, AMT, i, dmg)?;
        } else if free.is_none() && get(c, hp, TIMER, i)? == 0 {
            free = Some(i);
        } else if ins.is_none() && dmg < get(c, hp, AMT, i)? {
            ins = Some(i);
        }
    }
    if found.is_some_and(|f| ins.is_some_and(|n| f < n)) {
        ins = None;
    }
    if found.is_some() {
        free = None;
    }
    if found.is_none() && ins.is_some_and(|n| free.is_some_and(|f| n < f)) {
        free = None;
    }
    let mut slot = found;
    if let Some(n) = ins.filter(|&n| found.is_none_or(|f| n < f)).filter(|_| found.is_some() || free.is_none()) {
        for j in (n + 1..=found.unwrap_or(7)).rev() {
            for base in [TIMER, GID, AMT] {
                let v = get(c, hp, base, j - 1)?;
                put(c, hp, base, j, v)?;
            }
        }
        put(c, hp, GID, n, gid)?;
        put(c, hp, AMT, n, dmg)?;
        slot = Some(n);
    }
    let idx = match (slot, free) {
        (None, Some(f)) => {
            put(c, hp, GID, f, gid)?;
            put(c, hp, AMT, f, dmg)?;
            Some(f)
        }
        (s, _) => s,
    };
    if let Some(i) = idx {
        put(c, hp, TIMER, i, 1500)?;
    }
    let n = c.global_i32(PCT_BASE)?;
    let k = idx.unwrap_or(8) as i32;
    let pct = if n == 0 { 100 } else { c.global_i32(PCT_BASE + 4 + 4 * k.min(n - 1) as u64)? };
    Ok(pct.wrapping_mul(dmg) / 100)
}

/// Whether `age` has nothing to do, `word(off)` reading the component.
pub fn empty(word: impl Fn(u64) -> i32) -> bool {
    (0..8).all(|i| word(TIMER + 4 * i) <= 0)
}

/// Expires old slots. A slot that moves into an erased index is not aged on the same tick.
pub fn age(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    for i in 0..8 {
        let t = get(c, hp, TIMER, i)?;
        if t <= 0 {
            continue;
        }
        put(c, hp, TIMER, i, t.wrapping_sub(64))?;
        if t > 64 {
            continue;
        }
        for base in [TIMER, GID, AMT] {
            for j in i..7 {
                let v = get(c, hp, base, j + 1)?;
                put(c, hp, base, j, v)?;
            }
            put(c, hp, base, 7, 0)?;
        }
    }
    Ok(())
}
