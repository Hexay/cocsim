//! The bounce queue of a bouncing shot (Bowler): points past the target that each landing re-aims at.
use super::ability::{immunity_check, priority_max};
use super::mem::{Mem, Ptr, R};
use super::object::modifier_lookup;
use super::projectile_land::ProjCalls;
use super::shot_object::{NEW_BOUNCE_LIST, Proj, aim_at, data_of, load, store};
use super::vt::{x, y};

pub const SLOTS: [usize; 4] = [0x260, 0x268, 0x270, 0x278];
const QUEUED: usize = 0x280;
/// A point queued on a projectile under construction: the add gives it run storage (env_shot.rs `add_births`).
pub const NEW_POINT: Ptr = 0x74_0000_0000_0000;
const TAG: Ptr = 0xff_0000_0000_0000;

pub fn bounce_list(pr: &mut Proj, n: i32) {
    pr.set_i32(0x254, n);
    if n >= 1 && pr.ptr(0x258) == 0 {
        pr.set_ptr(0x258, NEW_BOUNCE_LIST);
    }
}

fn count(c: &mut impl Mem, data: Ptr, mods: Ptr) -> R<i32> {
    if mods != 0 && immunity_check(c, mods, 0x14)? {
        return priority_max(c, mods, 0x14, 0x180);
    }
    c.i32(data, 0x1ac, "data+0x1ac bounce count")
}

fn distance(c: &mut impl Mem, data: Ptr, mods: Ptr) -> R<i32> {
    if mods != 0 && immunity_check(c, mods, 0x15)? {
        return priority_max(c, mods, 0x14, 0x184);
    }
    c.i32(data, 0x200, "data+0x200 BounceDistance")
}

/// The number of bounces, which a character's attack mode can override. A bounce distance disables the mode override.
pub(super) fn bounces(c: &mut impl Mem, combat: Ptr, owner: Ptr, mods: Ptr) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mut b = count(c, data, mods)?;
    if c.get_type(owner)? == 1 {
        match c.i32(owner, 0x170, "char+0x170 mode")? {
            1 => b = 1,
            2 => b = 3,
            _ => {}
        }
    }
    Ok(if distance(c, data, mods)? < 1 { b } else { 0 })
}

/// Bounce points step past the target along the shooter-to-target direction, one bounce distance apart.
pub fn points(c: &mut impl Mem, combat: Ptr, t: Ptr) -> R<Vec<(i32, i32)>> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, owner)?;
    let dist = distance(c, data, mods)?;
    if t == 0 || dist < 1 {
        return Ok(Vec::new());
    }
    let (mut px, mut py) = (x(c, t)?, y(c, t)?);
    let (dx, dy) = (px.wrapping_sub(x(c, owner)?), py.wrapping_sub(y(c, owner)?));
    let l = (dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)).max(0) as u32).isqrt() as i32;
    let n = count(c, data, mods)?;
    if l < 1 || n < 2 {
        return Ok(Vec::new());
    }
    let (ux, uy) = (dx.wrapping_mul(0xff) / l, dy.wrapping_mul(0xff) / l);
    let step = (dist << 9) / 100;
    Ok((1..n).map(|_| {
        py = py.wrapping_add(uy.wrapping_mul(step) / 0xff);
        px = px.wrapping_add(ux.wrapping_mul(step) / 0xff);
        (px, py)
    }).collect())
}

/// At most four points are queued and any more are dropped.
pub fn queue(pr: &mut Proj, pts: &[(i32, i32)]) {
    for &p in pts {
        pr.set_u8(QUEUED, 1);
        if let Some(&s) = SLOTS.iter().find(|&&s| pr.ptr(s) == 0) {
            pr.set_ptr(s, encode(p));
        }
    }
}

fn encode(p: (i32, i32)) -> Ptr {
    NEW_POINT | (p.0 as u32 as u64 & 0xff_ffff) << 24 | (p.1 as u32 as u64 & 0xff_ffff)
}

/// The point of a NEW_POINT slot word.
pub fn decode(w: Ptr) -> Option<(i32, i32)> {
    let s24 = |v: u64| ((v as u32) << 8) as i32 >> 8;
    (w & TAG == NEW_POINT).then(|| (s24(w >> 24 & 0xff_ffff), s24(w & 0xff_ffff)))
}

/// Re-aims a landed shot at its next bounce point, if one is left.
pub fn pop(c: &mut impl ProjCalls, p: Ptr) -> R<()> {
    let mut slot = None;
    for s in SLOTS {
        let a = c.ptr(p, s as u64, "proj bounce slot")?;
        if a != 0 {
            slot = Some((s, a));
            break;
        }
    }
    c.write(p + 0x168, 8, 0, "proj+0x168 target (queue)")?;
    let Some((s, a)) = slot else { return Ok(()) };
    let at = (c.i32(a, 0, "bounce point x")?, c.i32(a, 4, "bounce point y")?);
    c.write(p + s as u64, 8, 0, "proj bounce slot (popped)")?;
    let old = load(c, p)?;
    let mut pr = Proj(old.0.clone());
    let pd = data_of(c, &pr)?;
    let (team, ground) = (pr.i32(0x1c8), pr.i32(0x1e8) == 0);
    aim_at(c, &mut pr, &pd, at, team, ground)?;
    pr.set_u8(0x1e4, 0);
    pr.set_i32(0x240, 0);
    store(c, p, &old, &pr)
}
