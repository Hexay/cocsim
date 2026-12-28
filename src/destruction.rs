//! Recounts the destruction percentage and stars after a building is lost.
use super::hit::HitCalls;
use super::mem::{DEF_CLASS_71, Ptr, R, missing};
use super::object::hitpoint_getter;

pub trait DestructionCalls: HitCalls {
    /// gom list 0 (+0x0) of the active village: its buildings.
    fn village_buildings(&mut self) -> R<Vec<Ptr>>;
    /// gom list 2 (+0x10): its projectiles.
    fn village_projectiles(&mut self) -> R<Vec<Ptr>>;
}

#[derive(Debug, PartialEq)]
pub enum Tail {
    /// The battle cannot end while an attacker projectile is still in flight.
    Running,
    Undecided,
}

fn mode(c: &mut impl HitCalls, level: Ptr) -> R<i32> {
    let p = c.ptr(level, 0x58, "level+0x58 game mode")?;
    c.i32(p, 0, "game mode state")
}

/// One star above 49% destruction, two at 100%, plus one for the Town Hall.
fn stars(c: &mut impl HitCalls, log: Ptr) -> R<i32> {
    let pct = c.i32(log, 0x1f8, "battle log+0x1f8 destruction %")?;
    let base = if pct == 100 { 2 } else { (pct > 49) as i32 };
    Ok(base + c.u8(log, 0x1e1, "battle log+0x1e1 TH destroyed")? as i32)
}

/// Counts living buildings with hit points, not including walls.
fn standing(c: &mut impl DestructionCalls) -> R<i32> {
    let mut n = 0;
    for b in c.village_buildings()? {
        let hp = hitpoint_getter(c, b)?;
        if hp == 0 {
            continue;
        }
        let data = c.ptr(b, 0x18, "obj+0x18 data")?;
        if c.def_word(data, DEF_CLASS_71, "BuildingClass+0x71 wall")? != 0 {
            continue;
        }
        if c.hp_read(hp, 0x20, 4, "hp+0x20 hp")? as i32 > 0 {
            n += 1;
        }
    }
    Ok(n)
}

pub fn recount(c: &mut impl DestructionCalls, level: Ptr) -> R<Tail> {
    let n = standing(c)?;
    let m = mode(c, level)?;
    let state = c.i32(level, 0x270, "level+0x270")?;
    if (m == 5 || m == 2) && state != 0xe && n < c.i32(level, 0x234, "level+0x234 standing")? {
        let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
        let before = stars(c, log)?;
        let total = c.i32(level, 0x230, "level+0x230 counted")?;
        let pct = 100 - if total != 0 { n * 100 / total } else { 0 };
        // The logged percentage never decreases.
        if pct >= c.i32(log, 0x1f8, "battle log+0x1f8 destruction %")? {
            c.set_i32(log, 0x1f8, pct, "battle log+0x1f8 destruction %")?;
        }
        if m != 5 && stars(c, log)? > before {
            return missing("unsupported star time bonus (game mode not 5)");
        }
    }
    c.set_i32(level, 0x234, n, "level+0x234 standing")?;
    if n < 1 {
        return Ok(Tail::Undecided);
    }
    for p in c.village_projectiles()? {
        if c.i32(p, 0x1c8, "projectile+0x1c8 team")? == 0 {
            return Ok(Tail::Running);
        }
    }
    Ok(Tail::Undecided)
}

/// One-time flags for the Town Hall falling and for destruction passing 24%, 49% and 74%.
pub fn star_flags(c: &mut impl HitCalls, level: Ptr) -> R<()> {
    let state = c.i32(level, 0x270, "level+0x270")?;
    let m = mode(c, level)?;
    if !(state == 8 || state == 5) || m == 5 {
        return Ok(());
    }
    let avatar = c.ptr(level, if (m as u32 | 2) == 3 { 0x48 } else { 0x50 }, "level avatar")?;
    if c.ptr(avatar, 0x90, "avatar+0x90 listener")? == 0 {
        return Ok(());
    }
    let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
    let pct = c.i32(log, 0x1f8, "battle log+0x1f8 destruction %")?;
    let th = c.u8(log, 0x1e1, "battle log+0x1e1 TH destroyed")? != 0;
    for (off, hit) in [(0x460, th), (0x461, pct > 0x18), (0x462, pct > 0x31), (0x463, pct > 0x4a)] {
        if hit && c.u8(level, off, "level star flag")? == 0 {
            c.write(level + off, 1, 1, "level star flag")?;
        }
    }
    Ok(())
}
