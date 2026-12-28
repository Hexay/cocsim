//! Hitbox overlap tests for piercing projectiles, in wrapping `i32` arithmetic.
pub type V = (i32, i32);

fn dot(a: V, b: V) -> i32 {
    a.0.wrapping_mul(b.0).wrapping_add(a.1.wrapping_mul(b.1))
}

pub fn sub(a: V, b: V) -> V {
    (a.0.wrapping_sub(b.0), a.1.wrapping_sub(b.1))
}

pub fn add(a: V, b: V) -> V {
    (a.0.wrapping_add(b.0), a.1.wrapping_add(b.1))
}

/// Edges are inclusive.
pub fn boxes_overlap(a0: V, a1: V, b0: V, b1: V) -> bool {
    a0.0 <= b1.0 && a0.1 <= b1.1 && b0.0 <= a1.0 && b0.1 <= a1.1
}

/// Edges are inclusive.
pub fn point_in_box(lo: V, hi: V, p: V) -> bool {
    lo.0 <= p.0 && lo.1 <= p.1 && p.0 <= hi.0 && p.1 <= hi.1
}

/// Whether `p` is in the rectangle at corner `a` with sides to `b` and `d`.
pub fn point_in_rectangle(a: V, b: V, d: V, p: V) -> bool {
    let (ab, ad, ap) = (sub(b, a), sub(d, a), sub(p, a));
    let u = dot(ap, ab);
    if u < 0 {
        return false;
    }
    let v = dot(ap, ad);
    u < dot(ab, ab) && v > -1 && v <= dot(ad, ad)
}

fn min_max(v: [i32; 4]) -> (i32, i32) {
    (v.into_iter().min().unwrap_or(0), v.into_iter().max().unwrap_or(0))
}

/// One separating axis: the rectangle's and the box's projections overlap.
fn axis_overlap(axis: V, rect: &[V; 4], lo: V, hi: V) -> bool {
    let (rmin, rmax) = min_max(rect.map(|c| dot(axis, c)));
    let (bmin, bmax) = min_max([(lo.0, lo.1), (hi.0, lo.1), (lo.0, hi.1), (hi.0, hi.1)].map(|c| dot(axis, c)));
    bmin <= rmax && rmin <= bmax
}

/// Separating-axis test of a rectangle against an axis-aligned box.
pub fn rect_box_overlap(rect: [V; 4], lo: V, hi: V) -> bool {
    if rect.iter().all(|c| c.0 < lo.0) || rect.iter().all(|c| c.1 < lo.1) {
        return false;
    }
    if rect.iter().all(|c| hi.0 < c.0) || rect.iter().all(|c| hi.1 < c.1) {
        return false;
    }
    axis_overlap(sub(rect[3], rect[2]), &rect, lo, hi) && axis_overlap(sub(rect[3], rect[1]), &rect, lo, hi)
}
