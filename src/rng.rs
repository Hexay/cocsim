//! Stateless battle randomness: every draw is a hash of an object's seed and a salt.

/// xorshift(14, 16, 5) of seed + salt, 31 bits.
fn hash(seed: u32, salt: u32) -> u32 {
    let sum = seed.wrapping_add(salt) as i32;
    let mut x = if sum == 0 { -1 } else { sum };
    x ^= x.wrapping_shl(14);
    x ^= x >> 16;
    ((x ^ x.wrapping_shl(5)) & 0x7fff_ffff) as u32
}

/// Offset of a spell's strike `n` (strike 0 hits the centre) within `r`, both in 1/512 tile. Each strike is redrawn,
/// up to 100 times, until it is far enough from the one before.
pub(crate) fn strike_offset(seed: u32, n: u32, r: i32) -> (i32, i32) {
    if r <= 0 || n == 0 {
        return (0, 0);
    }
    let sign = |salt: u32| (hash(seed, salt) & 1) as i32 * 2 - 1;
    let (mut px, mut py, mut x, mut y) = (0i32, 0i32, 0, 0);
    for _ in 0..n {
        let (mut s8, mut s10, mut s9) = (n * 7 + 9, n * 5 + 3, n * 11 + 0x20);
        for u in 0..100 {
            x = sign(s10) * (hash(seed, n + u) % r as u32) as i32;
            y = sign(s9) * (hash(seed, s8) % r as u32) as i32;
            if ((py + x) - px - y).unsigned_abs() > r as u32 / 3 {
                break;
            }
            (s10, s9, s8) = (s10 + 4, s9 + 15, s8 + 7);
        }
        (px, py) = (x, y);
    }
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strike_offsets_match_a_recorded_battle() {
        let got: Vec<_> = (0..6).map(|n| strike_offset(484_936_352, n, 1280)).collect();
        assert_eq!(got, [(0, 0), (302, -923), (-620, 1078), (620, -1078), (-139, -152), (1000, -384)]);
    }
}
