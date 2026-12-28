//! Group attackers such as the Grand Warden's keep their target while any member is still fighting it, and otherwise
//! drop it. A flying one waits for its slowest member.
use super::super::mem::{Ptr, R};
use super::super::object::{combat_getter, hitpoint_getter};
use super::super::vt::flies;
use super::slot::{Slot, target, winding};
use super::{LOCK, StepCalls, TARGET, kill_switch};

enum Hold {
    Keep,
    Lose(i32),
}

pub(super) fn hold(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, s: &mut Slot) -> R<()> {
    if winding(c, s)? || target(c, s)? == 0 {
        return Ok(());
    }
    let out = if c.i32(combat, 0x328, "combat+0x328 group timer")? == 0 {
        Hold::Lose(0)
    } else {
        let n = c.i32(combat, 0x38c, "combat+0x38c group count")?;
        if n == 0 {
            Hold::Keep
        } else if n < 1 {
            Hold::Lose(0)
        } else {
            members(c, combat, owner, s)?
        }
    };
    if let Hold::Lose(lock) = out {
        s.lose = true;
        s.lock = lock;
    }
    Ok(())
}

fn members(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, s: &Slot) -> R<Hold> {
    let tgt = target(c, s)?;
    let (mut merged, mut same_team, mut wait) = (0, 0, 0i32);
    let list = c.ptr(combat, 0x380, "combat+0x380 group")?;
    let mut j = 0u64;
    while (j as i64) < c.i32(combat, 0x38c, "combat+0x38c group count")? as i64 {
        let m = c.ptr(list, 8 * j, "group member")?;
        j += 1;
        let mdata = c.ptr(m, 0x18, "obj+0x18 data")?;
        let merge = c.def_word(mdata, 0x428, "CharacterData+0x428 MergeToCharacter")? != 0;
        if merge {
            merged += 1;
        }
        let mc = combat_getter(c, m)?;
        if mc == 0 {
            continue;
        }
        let mt = c.ptr(mc, TARGET, "member target")?;
        if mt == 0 {
            if c.frozen(m)? || c.u8(mc, 0x281, "member combat+0x281")? != 0 {
                return Ok(Hold::Keep);
            }
            wait = wait.max(c.i32(mc, LOCK, "member lock")?);
        } else if merge {
            let thp = hitpoint_getter(c, mt)?;
            let team = c.i32(thp, 0x14, "hitpoint+0x14 team")?;
            let ohp = hitpoint_getter(c, owner)?;
            if team == c.i32(ohp, 0x14, "hitpoint+0x14 team")? {
                same_team += 1;
            }
        }
        if mt == tgt || c.ptr(mc, super::GOAL, "member goal")? == tgt {
            return Ok(Hold::Keep);
        }
    }
    if merged != 0 && merged == same_team {
        return Ok(Hold::Keep);
    }
    if wait >= 1 && flies(c, owner)? {
        let cap = kill_switch(c, 0x58)?;
        return Ok(Hold::Lose(cap.min(wait + 0x40)));
    }
    Ok(Hold::Lose(0))
}
