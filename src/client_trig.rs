//! The client's integer trigonometry: degrees 0..359, 0 = +x, 90 = +y.

/// 1024 times the sine of 0 to 90 degrees, rounded.
const SIN: [i64; 91] = [
    0, 18, 36, 54, 71, 89, 107, 125, 143, 160, 178, 195, 213, 230, 248, 265, 282, 299, 316, 333, 350, 367, 384, 400, 416, 433, 449,
    465, 481, 496, 512, 527, 543, 558, 573, 587, 602, 616, 630, 644, 658, 672, 685, 698, 711, 724, 737, 749, 761, 773, 784, 796, 807,
    818, 828, 839, 849, 859, 868, 878, 887, 896, 904, 912, 920, 928, 935, 943, 949, 956, 962, 968, 974, 979, 984, 989, 994, 998, 1002,
    1005, 1008, 1011, 1014, 1016, 1018, 1020, 1022, 1023, 1023, 1024, 1024,
];

/// The arctangent of i / 128 in degrees, rounded.
const ATAN: [u32; 129] = [
    0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 8, 9, 9, 10, 10, 11, 11, 11, 12, 12, 13, 13, 14, 14, 14, 15, 15, 16, 16, 17,
    17, 17, 18, 18, 19, 19, 19, 20, 20, 21, 21, 21, 22, 22, 22, 23, 23, 24, 24, 24, 25, 25, 25, 26, 26, 27, 27, 27, 28, 28, 28, 29, 29,
    29, 30, 30, 30, 31, 31, 31, 32, 32, 32, 33, 33, 33, 34, 34, 34, 35, 35, 35, 35, 36, 36, 36, 37, 37, 37, 37, 38, 38, 38, 39, 39, 39,
    39, 40, 40, 40, 40, 41, 41, 41, 41, 42, 42, 42, 42, 43, 43, 43, 43, 44, 44, 44, 44, 45, 45, 45,
];

pub(crate) fn sin1024(d: u32) -> i64 {
    let d = (d % 360) as usize;
    match d {
        0..=90 => SIN[d],
        91..=180 => SIN[180 - d],
        181..=270 => -SIN[d - 180],
        _ => -SIN[360 - d],
    }
}

/// Bearing of (x, y) in whole degrees from a lookup table. (0, 0) gives 0.
pub(crate) fn atan2deg(x: i32, y: i32) -> u32 {
    let (ax, ay) = (x.unsigned_abs() as i64, y.unsigned_abs() as i64);
    let t = |minor: i64, major: i64| ATAN[((minor << 7) / major) as usize];
    match (x, y) {
        (0, 0) => 0,
        _ if x > 0 && y >= 0 => if ay < ax { t(ay, ax) } else { 90 - t(ax, ay) },
        _ if x <= 0 && y > 0 => if ax < ay { t(ax, ay) + 90 } else { 180 - t(ay, ax) },
        _ if x < 0 && y <= 0 => if ay < ax { t(ay, ax) + 180 } else { 270 - t(ax, ay) },
        _ => if ax < ay { t(ax, ay) + 270 } else { (360 - t(ay, ax)) % 360 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atan2deg_matches_the_war_furnace_facings() {
        // Map centre minus a Furnace position, turned by 180 degrees.
        assert_eq!(atan2deg(12800 - 15616, 12800 - 16256), 231);
        assert_eq!(atan2deg(12800 - 8448, 12800 - 13184), 355);
        assert_eq!(atan2deg(12800 - 14976, 12800 - 15616), 233);
        assert_eq!([atan2deg(1, 0), atan2deg(0, 1), atan2deg(-1, 0), atan2deg(0, -1)], [0, 90, 180, 270]);
    }
}
