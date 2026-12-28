//! Where a squad deploy puts its members: the tap snaps to a deployable subtile corner, the squad faces the map centre
//! and each member gets a pattern spot, snapped again if blocked.
use super::check_spawning::{angle, pattern_angle, pattern_ring, sin_scaled};
use super::mem::{Ptr, R};
use super::mover::{MoveCalls, atan2deg};
use super::trap_tick::IS_FLYING;
use serde_json::Value;

/// Snap window around the tap and around each member's spot.
const TAP_SNAP: i32 = 0x600;
const SPOT_SNAP: i32 = 0x200;
const BUILDING: i32 = 0;
const OBSTACLE: i32 = 3;
const TYPE_10: i32 = 10;
const HIDDEN: u64 = 0x11c;

/// One `Characters` entry of a squad at its level. Delays are in ms, with a single one shared by all when the list is
/// shorter than the count.
#[derive(Clone, Debug)]
pub struct Member {
    pub given: Vec<(u32, i32)>,
    pub ring: i32,
    pub data: u32,
    pub lvl: i32,
    pub count: i32,
    pub pattern: i32,
    pub dist: i32,
    pub delays: Vec<i32>,
}

/// A squad troop: its CharacterData gid and members.
#[derive(Clone, Debug)]
pub struct Squad {
    pub gid: u32,
    pub members: Vec<Member>,
}

impl Member {
    pub fn delay(&self, i: i32) -> i32 {
        self.delays.get(i as usize).or(self.delays.last()).copied().unwrap_or(0)
    }
}

/// Parses `[[squad gid, [[member gid, level index, count, pattern, distance, [delays], [[ability gid, level index],
/// …]], …], SquadData gid], …]`.
pub fn squads(v: &Value) -> Vec<Squad> {
    let int = |v: &Value| v.as_i64().map(|x| x as i32);
    let given = |a: &Value| Some((a[0].as_u64()? as u32, int(&a[1])?));
    let member = |m: &Value, ring: i32| Some(Member {
        given: m[6].as_array()?.iter().map(given).collect::<Option<_>>()?,
        ring,
        data: m[0].as_u64()? as u32,
        lvl: int(&m[1])?,
        count: int(&m[2])?,
        pattern: int(&m[3])?,
        dist: int(&m[4])?,
        delays: m[5].as_array()?.iter().filter_map(int).collect(),
    });
    v.as_array().into_iter().flatten().filter_map(|s| Some(Squad {
        gid: s[0].as_u64()? as u32,
        members: s[1].as_array()?.iter().map(|m| member(m, int(&s[2])?)).collect::<Option<_>>()?,
    })).collect()
}

/// A tile is deployable if it is on the map and nothing in its 3×3 neighbourhood blocks it. Fallen buildings still
/// block.
pub fn tile_deployable(c: &mut impl MoveCalls, tx: i32, ty: i32) -> R<bool> {
    let (w, h) = c.map_tiles()?;
    let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h;
    if !inside(tx, ty) {
        return Ok(false);
    }
    for x in tx - 1..=tx + 1 {
        for y in ty - 1..=ty + 1 {
            if !inside(x, y) {
                continue;
            }
            for o in c.tile_list(x, y)? {
                let blocks = match c.get_type(o)? {
                    BUILDING => {
                        let d = c.ptr(o, 0x18, "building+0x18 data")?;
                        c.def_word(d, HIDDEN, "BuildingData +0x11c Hidden")? == 0
                    }
                    OBSTACLE | TYPE_10 => true,
                    _ => false,
                };
                if blocks {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

/// The subtile corner nearest `p` by Chebyshev distance within ±r on a deployable tile, which must also be passable
/// unless `flying`.
fn nearest_deployable(c: &mut impl MoveCalls, p: (i32, i32), r: i32, flying: bool) -> R<Option<(i32, i32)>> {
    let mut best: Option<(i32, (i32, i32))> = None;
    for sx in (p.0 - r) >> 8..=(p.0 + r) >> 8 {
        for sy in (p.1 - r) >> 8..=(p.1 + r) >> 8 {
            let at = (sx << 8, sy << 8);
            let d = (p.0 - at.0).abs().max((p.1 - at.1).abs());
            if best.is_some_and(|b| d >= b.0) || !(flying || c.passable(0, sx, sy)?) || !tile_deployable(c, sx >> 1, sy >> 1)? {
                continue;
            }
            best = Some((d, at));
        }
    }
    Ok(best.map(|b| b.1))
}

/// The snapped tap; none: the command places nothing.
pub fn tap_snap(c: &mut impl MoveCalls, tap: (i32, i32)) -> R<Option<(i32, i32)>> {
    nearest_deployable(c, tap, TAP_SNAP, false)
}

/// Spot of member `i` around `o` for a squad heading `front`. A squad without a pattern forms a ring whose start angle
/// comes from its SquadData gid.
pub fn spread(m: &Member, i: i32, front: i32, o: (i32, i32)) -> (i32, i32) {
    let a = pattern_angle(m.pattern, i, m.count, front, angle(i, m.count, m.ring));
    let r = pattern_ring(m.pattern, i, m.count, m.dist);
    (o.0 + sin_scaled(a + 90, r), o.1 + sin_scaled(a, r))
}

/// Member `i` of `m` (CharacterData `data`): a flyer spreads about the tap, a walker about its snap `snap`.
pub fn member_spot(c: &mut impl MoveCalls, level: Ptr, tap: (i32, i32), snap: (i32, i32), m: &Member, data: Ptr, i: i32)
                   -> R<(i32, i32)> {
    let centre = (c.i32(level, 0x18, "level+0x18 map w")? / 2, c.i32(level, 0x1c, "level+0x1c map h")? / 2);
    let front = atan2deg((centre.0 - snap.0, centre.1 - snap.1));
    let flying = c.def_word(data, IS_FLYING, "CharacterData+0x230 IsFlying")? != 0;
    let o = if flying { tap } else { snap };
    let s = spread(m, i, front, o);
    if (flying || c.passable(0, s.0 >> 8, s.1 >> 8)?) && tile_deployable(c, s.0 >> 9, s.1 >> 9)? {
        return Ok(s);
    }
    Ok(nearest_deployable(c, s, SPOT_SNAP, flying)?.unwrap_or(o))
}
