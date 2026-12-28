//! A defender left without a target returns to its patrol, raising the alert if an attacker is near its home.
use super::mem::{Ptr, R, missing};
use super::mover::clear_path;
use super::object::{combat_getter, hitpoint_getter, hp_0_test};
use super::vt::data_type;
use super::waypoint_leg::{LegCalls, comp_b8, next_waypoint_leg};

pub trait HomeCalls: LegCalls {
    /// Centre (vt+0x38 / +0x40) of the follow object +0x168.
    fn follow_centre(&mut self, mov: Ptr, follow: Ptr) -> R<(i32, i32)>;
    fn side_characters(&mut self, owner: Ptr) -> R<Vec<Ptr>>;
}

fn team(c: &mut impl HomeCalls, obj: Ptr) -> R<Option<i32>> {
    let hp = hitpoint_getter(c, obj)?;
    Ok(if hp == 0 { None } else { Some(c.i32(hp, 0x14, "hp+0x14 team")?) })
}

fn flyer_hits_ground(c: &mut impl HomeCalls, ch: Ptr) -> R<bool> {
    let combat = c.ptr(ch, 0x40, "obj+0x40 combat")?;
    if combat == 0 || c.u8(ch, 0x34, "obj+0x34 component bits")? >> 1 & 1 == 0 {
        return Ok(false);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(c.u8(data, 0xd5, "data+0xd5")? != 0)
}

fn home_loop(c: &mut impl HomeCalls, mov: Ptr, owner: Ptr, home: Ptr) -> R<()> {
    if comp_b8(c, home)? == 0 {
        return missing("unsupported home lookup (home +0xb8 unset)");
    }
    if !hp_0_test(c, home)? && fallen_home_drops(c, owner)? {
        return missing("unsupported fallen home (owner data vt+0x20)");
    }
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    next_waypoint_leg(c, mov, level)?;
    c.write(mov + 0x19d, 1, 1, "mov+0x19d patrolling")
}

/// Whether a destroyed home is dropped. Assumed: never for characters.
fn fallen_home_drops(c: &mut impl HomeCalls, owner: Ptr) -> R<bool> {
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    if data_type(c, data)? == 3 {
        return Ok(false);
    }
    missing("unsupported fallen home of non-character data (data vt+0x20)")
}

pub fn home_walk(c: &mut impl HomeCalls, mov: Ptr) -> R<()> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    if team(c, owner)? == Some(0) {
        return Ok(());
    }
    let home = c.ptr(mov, 0x118, "mov+0x118 home")?;
    if home != 0 {
        home_loop(c, mov, owner, home)?;
    }
    let follow = c.ptr(mov, 0x168, "mov+0x168 follow")?;
    if follow == 0 {
        return Ok(());
    }
    let was = c.u8(mov, 0x19d, "mov+0x19d patrolling")?;
    c.write(mov + 0x19d, 1, 1, "mov+0x19d patrolling")?;
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    let radius = (c.def_word(data, 0x43c, "CharacterData+0x43c AlertRadius")? as i32) >> 9;
    let mut alert = 0;
    if radius >= 1 {
        let combat = combat_getter(c, owner)?;
        let air = if combat == 0 {
            false
        } else {
            let cdata = c.ptr(combat, 0x18, "combat+0x18 data")?;
            c.u8(cdata, 0xd1, "data+0xd1 AirTargets")? != 0
        };
        let home = c.follow_centre(mov, follow)?;
        let mut best = u32::MAX;
        for ch in c.side_characters(owner)? {
            if team(c, ch)? == Some(1) || !hp_0_test(c, ch)? {
                continue;
            }
            if !air && c.u8(ch, 0x190, "char+0x190 flying")? != 0 && !flyer_hits_ground(c, ch)? {
                continue;
            }
            let dx = c.i32(ch, 0x20, "obj+0x20 x")?.wrapping_sub(home.0) >> 9;
            let dy = c.i32(ch, 0x24, "obj+0x24 y")?.wrapping_sub(home.1) >> 9;
            let d = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32;
            if d < radius.wrapping_mul(radius) as u32 && d < best {
                (alert, best) = (ch, d);
            }
        }
    }
    let alerted = c.u8(mov, 0x19e, "mov+0x19e alert")?;
    c.write(mov + 0x19e, 1, (alert != 0) as u64, "mov+0x19e alert")?;
    if was != 0 && alerted == 0 && alert != 0 {
        c.write(mov + 0x19f, 1, 1, "mov+0x19f alert raised")?;
    }
    if alert != 0 {
        let p = (c.i32(alert, 0x20, "obj+0x20 x")?, c.i32(alert, 0x24, "obj+0x24 y")?);
        c.set_i32(mov, 0x188, p.0, "mov+0x188 alert x")?;
        c.set_i32(mov, 0x18c, p.1, "mov+0x18c alert y")?;
    }
    if was == 0 {
        clear_path(c, mov)?;
    }
    Ok(())
}
