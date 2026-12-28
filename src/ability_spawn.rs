//! Releases the troops an ability spawns (Super Yeti's Yetimites).
use super::ability::data_has_property;
use super::ability_activate::lv_u8;
use super::ability_arrow::ArrowCalls;
use super::building_spawn::{Crew, building_spawn};
use super::check_spawning::{Args, Given, Kid, check_spawning};
use super::mem::{Mem, Ptr, R, missing};
use super::mover::MoveCalls;
use super::object::{hp_0_test, movement_getter};
use super::vt;

/// Releases more troops as damage crosses each new interval, up to the troop count.
pub fn damage_spawn_release(c: &mut impl ArrowCalls, ab: Ptr, d: Ptr) -> R<()> {
    if c.u8(ab, 0xca, "ability+0xca active")? == 0 || !data_has_property(c, d, 0x2b)? {
        return Ok(());
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let count = c.i32(d, 0x2d0, "ability data+0x2d0 TroopCount")?;
    if c.get_type(owner)? == 0 && !hp_0_test(c, owner)? && lv_u8(c, ab, 0x140)? != 0 {
        return c.set_i32(ab, 0x130, count, "ability+0x130 released");
    }
    let per = (c.i32(d, 0x2d8, "ability data+0x2d8")? as u32).max(1) as i32;
    let bucket = c.i32(ab, 0xf4, "ability+0xf4")? / per;
    let released = c.i32(ab, 0x130, "ability+0x130 released")?;
    if bucket == c.i32(ab, 0x128, "ability+0x128 bucket")? || released >= count {
        return Ok(());
    }
    c.set_i32(ab, 0x128, bucket, "ability+0x128 bucket")?;
    let mut due = count;
    if data_has_property(c, d, 0x33)? {
        let per_damage = c.i32(d, 0x2e8, "ability data+0x2e8 SpawnnedTroopsPerDamage")?.wrapping_mul(100);
        due = if per_damage != 0 { c.i32(ab, 0x134, "ability+0x134 damage")? / per_damage } else { 0 };
    }
    let left = due.wrapping_sub(released);
    let n = if left < 1 { 0 } else { left.min(c.i32(d, 0x2dc, "ability data+0x2dc SpawnnedTroopsPerHit")?) };
    release(c, ab, n)
}

pub fn release(c: &mut impl ArrowCalls, ab: Ptr, n: i32) -> R<()> {
    if n < 1 {
        return Ok(());
    }
    c.release_troops(ab, n)?;
    count_released(c, ab, n)
}

pub fn count_released(c: &mut impl Mem, ab: Ptr, n: i32) -> R<()> {
    let released = c.i32(ab, 0x130, "ability+0x130 released")?;
    c.set_i32(ab, 0x130, released.wrapping_add(n), "ability+0x130 released")
}

pub fn ability_spawn(c: &mut impl MoveCalls, ab: Ptr, n: i32) -> R<Vec<Kid>> {
    if n < 1 {
        return Ok(Vec::new());
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let building = c.get_type(owner)? != 1;
    let d =c.ptr(ab, 0x18, "ability+0x18 data")?;
    let troop = c.ptr(d, 0x2c8, "ability data+0x2c8 SpawnedTroop")?;
    let gid = c.i32(troop, 0x18, "CharacterData+0x18 GlobalID")? as u32;
    let level = c.i32(d, 0x2d4, "ability data+0x2d4 TroopLevel")?;
    let mut avatar = false;
    if c.u8(d, 0x2e0, "ability data+0x2e0 CopySpawnnedTroopLevelFromAvatar")? != 0 {
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        // A defender uses its village owner's level of the troop. NPC and event army levels do not occur in war
        // battles.
        let lv = c.ptr(owner, 8, "obj+0x8 level")?;
        avatar = hp != 0 && c.i32(hp, 0x14, "hp+0x14 team")? == 1
            || c.ptr(lv, 0x50, "level+0x50 attacking avatar")? != 0;
        if avatar && c.u8(d, 0x3e4, "ability data+0x3e4 AffectOtherTeam")? != 0 {
            return missing("unsupported avatar level of a troop for the other team");
        }
    }
    let given = if c.u8(d, 0x2e1, "ability data+0x2e1 GiveAbilityToSpawnedTroop")? != 0 {
        let g = c.ptr(d, 0x240, "ability data+0x240 GivenAbility")?;
        if g == 0 {
            None
        } else {
            let gid = c.i32(g, 0x18, "SpecialAbilityData+0x18 GlobalID")? as u32;
            Some(Given { data: g, gid, lvl: c.i32(d, 0x248, "ability data+0x248 GivenAbilityLevel")? })
        }
    } else {
        None
    };
    // Cloning Cloak copies carry the lifetime of the given ability.
    let cloak = match given {
        Some(g) if !building && troop == c.ptr(owner, 0x18, "char+0x18 data")? => Some(g),
        _ => None,
    };
    if let Some(g) = cloak {
        let t = c.level_word(g.data, 0x248, g.lvl, "SpecialAbilityData +0x248 DeactivateAfterTime")? as i32;
        lifetime(c, owner, true, t / 64 + 1)?;
    }
    let pattern = c.i32(d, 0x2ec, "ability data+0x2ec SpawnPattern")?;
    let r = c.i32(d, 0x2f0, "ability data+0x2f0 SpawnDist")?;
    let mut team = -1;
    if c.u8(d, 0x3e4, "ability data+0x3e4 AffectOtherTeam")? != 0 {
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        if hp != 0 {
            team = c.i32(hp, 0x14, "hp+0x14 team")?;
            if team >= 0 {
                team = 1 - team;
            }
        }
    }
    let (x, y) = (vt::x(c, owner)?, vt::y(c, owner)?);
    if building {
        let a = Crew { troop: (troop, gid), n, lvl: level, shield: 0, at: (x, y), pattern, leap: r, team, avatar };
        return building_spawn(c, owner, &a);
    }
    let a = Args { troop: Some((troop, gid)), count: n, level, x, y, pattern, r, team, given, avatar };
    let kids = check_spawning(c, owner, &a, None, None)?;
    if cloak.is_some() {
        lifetime(c, owner, false, 0)?;
    }
    Ok(kids)
}

fn lifetime(c: &mut impl Mem, ch: Ptr, on: bool, life: i32) -> R<()> {
    c.write(ch + 0x18f, 1, on as u64, "char+0x18f lifetime")?;
    c.set_i32(ch, 0x1d0, life, "char+0x1d0 lifetime")?;
    let mov = movement_getter(c, ch)?;
    if mov == 0 {
        return Ok(());
    }
    let v = if on {
        0
    } else {
        let d = c.ptr(ch, 0x18, "char+0x18 data")?;
        (c.def_word(d, 0x3e0, "CharacterData +0x3e0")? != 0) as u64
    };
    c.write(mov + 0x1a2, 1, v, "mov+0x1a2")
}
