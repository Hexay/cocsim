//! Troops released by a building: a crafted defense's leftover ammo and the Town Hall variants' waves.
use super::char_ctor::cdata;
use super::check_spawning::{Kid, angle, pattern_angle, sin_scaled};
use super::mem::{Ptr, R};
use super::mover::MoveCalls;
use super::object::hitpoint_getter;
use super::spell_summon::{C_JUMPER, spawn_window};
use super::trap_tick::snap_passable;
use super::vt;

const LEAP: i32 = 700;

/// The call struct: count +8, level +0xc, shield ms +0x10, spot +0x14 / +0x18, pattern +0x2c, leap +0x30 (−1: `LEAP`),
/// team +0x34 (−1: the building's).
pub struct Crew {
    pub troop: (Ptr, u32),
    pub n: i32,
    pub lvl: i32,
    pub shield: i32,
    pub at: (i32, i32),
    pub pattern: i32,
    pub leap: i32,
    pub team: i32,
    /// `lvl` is the owning avatar's, served by the host (`Kid::avatar`)
    pub avatar: bool,
}

/// With a pattern the spot is the front edge along the turret angle +0x15c. A flyer lands half a tile out, a troop
/// without Speed on the spot, any other on the snapped one (none open: no child); then the leap, and the 3600000 ms hold
/// with its pick for a jumper or a defender.
pub fn building_spawn(c: &mut impl MoveCalls, bld: Ptr, a: &Crew) -> R<Vec<Kid>> {
    let ((data, gid), n) = (a.troop, a.n);
    let top = cdata(c, data, 0xc8, "CharacterData+0xc8 level count")? as i32 - 1;
    let lvl = if a.lvl < 1 { 0 } else { a.lvl.min(top) };
    let team = if a.team < 0 {
        let hp = hitpoint_getter(c, bld)?;
        c.i32(hp, 0x14, "hp+0x14 team")?
    } else {
        a.team
    };
    let ((mut x, mut y), mut dir) = (a.at, 0);
    if a.pattern != 0 {
        let half = vt::width(c, bld)? * 0x100;
        dir = c.i32(bld, 0x15c, "bld+0x15c turret angle")? / 1000;
        (x, y) = (x + sin_scaled(dir + 90, half), y + sin_scaled(dir, half));
    }
    let bgid = c.i32(bld, 0x30, "obj+0x30 gid")?;
    let flying = cdata(c, data, 0x230, "CharacterData+0x230 IsFlying")? != 0;
    let still = cdata(c, data, 0x220, "CharacterData+0x220 Speed")? == 0;
    let push = (cdata(c, data, 0x280, "CharacterData+0x280 PushbackSpeed")? as i32).max(1);
    let hold = cdata(c, data, C_JUMPER, "CharacterData+0x232 IsJumper")? != 0 || team == 1 && c.global_u8(0xe1)? != 0;
    let leap = match (flying && n == 1, a.leap) {
        (true, _) => 0,
        (_, -1) => LEAP,
        (_, r) => r,
    };
    let mut out = Vec::new();
    for i in 0..n {
        let deg = pattern_angle(a.pattern, i, n, dir, angle(i, n, bgid));
        let at = if flying && n > 1 {
            (x + sin_scaled(deg + 90, 0x200), y + sin_scaled(deg, 0x200))
        } else if flying || still {
            (x, y)
        } else {
            let level = c.ptr(bld, 8, "obj+0x8 level")?;
            let window = spawn_window(c, level)?;
            let Some(spot) = snap_passable(c, x, y, window)? else { continue };
            spot
        };
        let leap = (leap > 0).then(|| ((sin_scaled(deg + 90, leap), sin_scaled(deg, leap)), (leap << 1) / (push * 3)));
        out.push(Kid { data, gid, lvl, team, at, leap, wait: None, listed: None, hold, given: None, avatar: a.avatar,
                       life: None, master: None, face: None, inherit: None, abilities_from: [None, None],
                       crew: Some(a.shield) });
    }
    Ok(out)
}
