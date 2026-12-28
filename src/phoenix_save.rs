//! The Phoenix save: a lethal hit on the hero brings out the Egg, which later hatches into the dormant Phoenix.
use super::ability_arrow::ArrowCalls;
use super::ability_on_death::on_death;
use super::char_ctor::clevel;
use super::fire_aim::{Projectile, facing};
use super::master_re_find::master_died;
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::pierce_victim::lethal_hit;
use super::projectile_land::ProjCalls;
use super::shot::{ability_hit_spell, pdata};
use super::shot_object::{PData, aim_track, construct, launch};
use super::spell_status::apply_stun;
use super::spell_watch::notify_watchers;
use super::vt::{x, y};

/// How long the Phoenix keeps its hero immortal at this ability level.
const SAVE_MS: u64 = 0x7d8;

pub trait PhoenixCalls: ProjCalls + ArrowCalls {}
impl<T: ProjCalls + ArrowCalls> PhoenixCalls for T {}

fn alt_projectile(c: &mut impl PhoenixCalls, egg: Ptr) -> R<Projectile> {
    let combat = combat_getter(c, egg)?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    match c.projectiles(data, true)?.list.first().copied().flatten() {
        Some(p) if p.gid != 0 => Ok(p),
        _ => missing("Egg without an AltProjectile"),
    }
}

fn abilities(c: &mut impl PhoenixCalls, obj: Ptr) -> R<Vec<Ptr>> {
    let mods = modifier_lookup(c, obj)?;
    if mods == 0 {
        return Ok(Vec::new());
    }
    c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")
}

/// Leaves the hero immortal at 1 HP and stunned while the Egg is in flight.
pub fn save(c: &mut impl PhoenixCalls, ch: Ptr, egg: Ptr) -> R<()> {
    let data = c.ptr(egg, 0x18, "obj+0x18 data")?;
    let lvl = c.i32(egg, 0x140, "char+0x140 level")?;
    let ms = clevel(c, data, SAVE_MS, lvl, "CharacterData HeroDeathAbilitySpell ImmortalTime")? as i32;
    let p = alt_projectile(c, egg)?;
    let travel = c.pdata(p.gid, 0xb0, "ProjectileData+0xb0 FixedTravelTime")?;
    let hp = hitpoint_getter(c, ch)?;
    // +0x20 / +0x31 / +0x9c are the hit's own words (hp_read / hp_write), +0x98 is not
    if c.hp_read(hp, 0x31, 1, "hp+0x31 revived")? == 0 {
        c.set_i32(hp, 0x98, ms.wrapping_add(travel), "hp+0x98 extra life")?;
    }
    c.set_hp_i32(hp, 0x9c, 0, "hp+0x9c")?;
    c.set_hp_i32(hp, 0x20, 1, "hp+0x20 hp")?;
    c.hp_write(hp, 0x31, 1, 1, "hp+0x31 revived")?;
    for ab in abilities(c, ch)? {
        on_death(c, ab)?;
    }
    c.write(ch + 0x1a4, 1, 1, "char+0x1a4 saved")?;
    apply_stun(c, ch, travel / 64)?;
    let combat = combat_getter(c, ch)?;
    if combat != 0 {
        c.set_i32(combat, 0x278, 1, "combat+0x278 untargetable")?;
    }
    notify_watchers(c, ch)?;
    c.write(ch + 0x1a5, 1, 1, "char+0x1a5 hatch pending")
}

/// `ec` is the Egg's combat component.
pub fn hatch(c: &mut impl PhoenixCalls, ec: Ptr) -> R<()> {
    let egg = c.ptr(ec, 8, "combat+0x8 owner")?;
    for ab in abilities(c, egg)? {
        master_died(c, ab)?;
    }
    let (ex, ey) = (x(c, egg)?, y(c, egg)?);
    let p = alt_projectile(c, egg)?;
    let pd = pdata(c, &p)?;
    let mut pr = construct(c, &pd, egg)?;
    let mods = modifier_lookup(c, egg)?;
    ability_hit_spell(c, mods, &mut pr)?;
    launch(c, &mut pr, &pd, egg, ex, ey)?;
    let master = c.ptr(ec, 0x498, "combat+0x498 master")?;
    let salt = c.i32(ec, 0x110, "combat+0x110 shots")?;
    aim_track(c, &mut pr, &PData { random_hit: false, ..pd }, (ex, ey), salt, master)?;
    c.add_projectile(pr);
    c.set_i32(ec, 0x110, salt.wrapping_add(1), "combat+0x110 shots")?;
    let n = c.i32(ec, 0x114, "combat+0x114")?;
    c.set_i32(ec, 0x114, n.wrapping_add(1), "combat+0x114")?;
    let ph = c.ptr(egg, 0x1e8, "Egg+0x1e8 Phoenix")?;
    if ph != 0 && (c.i32(ph, 0x144, "char+0x144 deploy delay")? > 0 || c.i32(ph, 0x148, "char+0x148 spawn idle")? > 0) {
        wake(c, ph, egg, ex, ey)?;
    }
    c.write(ec + 0x498, 8, 0, "combat+0x498 master")?;
    let hp = hitpoint_getter(c, egg)?;
    if c.i32(egg, 0x144, "char+0x144 deploy delay")? < 1 {
        lethal_hit(c, hp)?;
    } else {
        c.set_hp_i32(hp, 0x20, 0, "no hp+0x20 hp word")?;
    }
    spawn_delay(c, egg, 3_600_000)?;
    let data = c.ptr(egg, 0x18, "obj+0x18 data")?;
    let show = c.def_word(data, 0x1a4, "CharacterData +0x1a4 DeathShowTimeMS")? as i32;
    c.set_i32(egg, 0x130, show.wrapping_add(1), "no char+0x130 dead ms word")
}

/// Places the Phoenix at the Egg, facing the same way.
fn wake(c: &mut impl PhoenixCalls, ph: Ptr, egg: Ptr, ex: i32, ey: i32) -> R<()> {
    let data = c.ptr(ph, 0x18, "obj+0x18 data")?;
    if c.def_word(data, 0x220, "CharacterData +0x220 Speed")? == 0 {
        return missing("unsupported heading of a speed-0 character");
    }
    let mov = movement_getter(c, ph)?;
    c.set_i32(ph, 0x20, ex, "char+0x20 x")?;
    c.set_i32(ph, 0x24, ey, "char+0x24 y")?;
    c.set_i32(mov, 0x18 + 0x58, ex, "mov P+0x58 x")?;
    c.set_i32(mov, 0x18 + 0x5c, ey, "mov P+0x5c y")?;
    spawn_delay(c, ph, 1)?;
    for ab in abilities(c, ph)? {
        master_died(c, ab)?;
    }
    let heading = facing(c, egg)?;
    c.set_i32(mov, 0x18 + 0x54, heading, "mov P+0x54 heading")?;
    notify_watchers(c, ph)
}

fn spawn_delay(c: &mut impl PhoenixCalls, ch: Ptr, ms: i32) -> R<()> {
    c.set_i32(ch, 0x144, ms, "char+0x144 deploy delay")?;
    if ms > 0 {
        c.write(ch + 0x18d, 1, 1, "char+0x18d spawn idle pending")?;
    }
    Ok(())
}
