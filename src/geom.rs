pub const MAP_TILES: i32 = 50;

pub fn isqrt(n: i64) -> i64 {
    (n.max(0) as u64).isqrt() as i64
}
