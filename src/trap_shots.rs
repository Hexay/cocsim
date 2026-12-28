//! Projectile traps such as the Air Bomb and Seeking Air Mine launch one tracking shot at each target. The Builder Base
//! penetrating variant is not handled.
use super::ability_arrow::ArrowCalls;
use super::extra_health::chars_within;
use super::fire_aim::Projectile;
use super::hit::HP;
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter};
use super::shot::pdata;
use super::shot_object::{aim_track, construct, launch};
use super::step::is_siege;
use super::trap_single::{TOTEM, TrapCalls, housing};
use super::trap_tick::centre;
use super::trap_trigger::{PENETRATING, PROJECTILE_COUNT, counts_one};

const DAMAGE: u64 = 0x1d0;
const DAMAGE_RADIUS: u64 = 0x1d8;
const AIR_TRIGGER: u64 = 0x1c8;
const GROUND_TRIGGER: u64 = 0x1c9;
const MIN_HOUSING: u64 = 0x220;
const PICK_RADIUS: u64 = 0x280;
/// +0x288 / +0x28c / +0x290 Pushback, PushbackTime, PushbackHousingLimit → projectile +0x1ec / +0x1f0 / +0x1f4
const PUSH: [(u64, usize); 3] = [(0x288, 0x1ec), (0x28c, 0x1f0), (0x290, 0x1f4)];

/// `gid` is the projectile's GlobalID and `tl` the trap's level.
pub fn trap_shots(c: &mut (impl TrapCalls + ArrowCalls), trap: Ptr, d: Ptr, tl: i32, gid: u32) -> R<()> {
    if c.def_word(d, PENETRATING, "TrapData+0x1e0 PenetratingProjectile")? != 0 {
        return missing("unsupported penetrating trap projectile");
    }
    let at = centre(c, trap)?;
    let list = targets(c, d, at)?;
    let most = c.level_word(d, PROJECTILE_COUNT, tl, "TrapData+0x278 MaxProjectileCount")?.max(1) as usize;
    let p = Projectile { tracks: true, spread: 0, pull: c.pdata(gid, 0xe7, "ProjectileData+0xe7")? != 0, gid, drawn: (0, 0) };
    let pd = pdata(c, &p)?;
    for t in list.into_iter().take(most) {
        let mut pr = construct(c, &pd, trap)?;
        launch(c, &mut pr, &pd, trap, at.0, at.1)?;
        aim_track(c, &mut pr, &pd, at, 0, t)?;
        pr.set_i32(0x1c4, c.level_word(d, DAMAGE_RADIUS, tl, "TrapData+0x1d8 DamageRadius")? as i32);
        for (off, to) in PUSH {
            pr.set_i32(to, c.level_word(d, off, 0, "TrapData pushback")? as i32);
        }
        pr.set_i32(0x1c8, 1);
        pr.set_i32(0x198, c.level_word(d, DAMAGE, tl, "TrapData+0x1d0 Damage")? as i32);
        c.add_projectile(pr);
    }
    Ok(())
}

/// Live, landed attackers in range on the trigger layers, nearest first. A one-unit trap also needs
/// `MinTriggerHousingLimit`, sieges aside.
fn targets(c: &mut impl TrapCalls, d: Ptr, (x, y): (i32, i32)) -> R<Vec<Ptr>> {
    let air = c.level_word(d, AIR_TRIGGER, 0, "TrapData+0x1c8 AirTrigger")? != 0;
    let ground = c.level_word(d, GROUND_TRIGGER, 0, "TrapData+0x1c9 GroundTrigger")? != 0;
    let mask = match (air, ground) {
        (true, true) => 0,
        (true, false) => 1,
        _ => 2,
    };
    let radius = c.level_word(d, PICK_RADIUS, 0, "TrapData+0x280 target range")? as i32;
    let min = if counts_one(c, d)? { c.level_word(d, MIN_HOUSING, 0, "TrapData+0x220 MinTriggerHousingLimit")? as i32 } else { i32::MIN };
    let mut list = Vec::new();
    for ch in chars_within(c, (x, y), radius, mask)? {
        let (hp, combat) = (hitpoint_getter(c, ch)?, combat_getter(c, ch)?);
        let (data, h) = housing(c, ch)?;
        if c.def_word(data, TOTEM, "CharacterData+0x233 IsTotem")? != 0 || hp == 0 || combat == 0
            || c.i32(hp, 0x14, "hp+0x14 team")? != 0 || c.hp_i32(hp, HP, "hp+0x20 hp")? <= 0
            || c.i32(ch, 0x144, "char+0x144 deploy delay")? >= 1 || c.i32(ch, 0x148, "char+0x148 spawn idle")? >= 1
            || c.i32(combat, 0x278, "combat+0x278")? >= 1 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0
            || h < min && !is_siege(c, ch)? {
            continue;
        }
        let (dx, dy) = (c.i32(ch, 0x20, "obj+0x20 x")?.wrapping_sub(x), c.i32(ch, 0x24, "obj+0x24 y")?.wrapping_sub(y));
        let d2 = (dx.wrapping_mul(dx) as u32).wrapping_add(dy.wrapping_mul(dy) as u32);
        list.push((d2, c.i32(ch, 0x30, "obj+0x30 gid")?, ch));
    }
    list.sort_unstable();
    Ok(list.into_iter().map(|e| e.2).collect())
}
