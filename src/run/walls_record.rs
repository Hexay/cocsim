//! The walls on a unit's path, next wall last. The list belongs to the unit and survives between plans, so a failed
//! re-plan still reads the earlier one.
use crate::mem::{ADDR_MASK, Ptr};

pub const WALLS: u8 = 31;

fn word(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

pub fn encode(walls: &[(Ptr, i32)]) -> Vec<u8> {
    let n = walls.len() as i32;
    let mut b = Vec::with_capacity(0x10 + 16 * walls.len());
    [n, n, n, 0].iter().for_each(|w| b.extend_from_slice(&w.to_le_bytes()));
    for (w, d) in walls.iter().rev() {
        b.extend_from_slice(&w.to_le_bytes());
        b.extend_from_slice(&d.to_le_bytes());
        b.extend_from_slice(&[0; 4]);
    }
    b
}

/// The kept entries of a record; a capped record (kept < count) holds the next `kept` walls only.
pub fn decode(b: &[u8]) -> Vec<(Ptr, i32)> {
    if b.len() < 0x10 {
        return Vec::new();
    }
    let kept = (word(b, 4).max(0) as usize).min((b.len() - 0x10) / 16);
    let at = |k: usize| {
        let o = 0x10 + 16 * k;
        (u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) & ADDR_MASK, word(b, o + 8))
    };
    (0..kept).rev().map(at).collect()
}

/// The list as the client reads it: the first `count` (+0xcc) entries; None when the record kept fewer.
pub fn live(mut walls: Vec<(Ptr, i32)>, count: i32) -> Option<Vec<(Ptr, i32)>> {
    let n = count.max(0) as usize;
    if n > walls.len() {
        return None;
    }
    walls.truncate(n);
    Some(walls)
}
