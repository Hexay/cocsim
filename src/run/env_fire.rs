//! Static data needed to fire: the projectile lists of attackers and of ability levels.
use crate::fire_aim::{Projectile, Projectiles};
use crate::mem::{Ptr, R, missing};
use crate::memory::Memory;

const DATA_PROJ: u64 = 0x10100;
const DATA_PROJ_HP: u64 = 0x10300;
const DATA_PROJ_TYPE: u64 = 0x10500;
const DATA_PROJ_GID: u64 = 0x10600;
const ABILITY_PREF_CLASS: u64 = 0x10800;
const LEN: u64 = 0xf0;

pub const LOGIC_SPELL: u8 = 35;

/// Every live spell object.
pub fn spells(m: &Memory) -> Vec<Ptr> {
    m.img.objs.pool(LOGIC_SPELL).to_vec()
}

pub fn projectiles(m: &Memory, data: Ptr, alt: bool) -> R<Projectiles> {
    from_columns(|off, what| m.data_pseudo(data, off, what), alt, Vec::new())
}

/// The level data's lists of an ability (SpecialAbilityData `sad` = ability +0x10, level = ability +0x58), by the
/// SpecialAbilityData GlobalID.
pub fn ability_projectiles(m: &Memory, sad: Ptr, level: usize) -> R<Projectiles> {
    let col = |off, what: &str| m.data_level(sad, off, level, what);
    let n = col(DATA_PROJ_TYPE + LEN, "ability data+0x1ec ProjectileVariantByTargetType count")?;
    let by_type = (0..n.max(0) as u64).map(|i| col(DATA_PROJ_TYPE + i, "ability data+0x1e0 ProjectileVariantByTargetType")
        .map(|v| v as i32)).collect::<R<Vec<_>>>()?;
    from_columns(col, false, by_type)
}

/// The level data's +0x40 PreferedTargetBuildingClass, at its served class address (preferences.rs).
pub fn ability_pref_class(m: &Memory, sad: Ptr, level: usize) -> R<Ptr> {
    match m.data_level(sad, ABILITY_PREF_CLASS, level, "ability data+0x40 class")? {
        -1 => missing("ability data+0x40 PreferedTargetBuilding (not served)"),
        gid => Ok(m.data_addr(gid as u32)),
    }
}

/// The level data's +0x1f0 ProjectileOnActivation, served in the alt list slot.
pub fn ability_on_activation(m: &Memory, sad: Ptr, level: usize) -> R<Option<Projectile>> {
    let col = |off, what: &str| m.data_level(sad, off, level, what);
    Ok(from_columns(col, true, Vec::new())?.list.first().copied().flatten())
}

fn from_columns(col: impl Fn(u64, &str) -> R<i64>, alt: bool, by_type: Vec<i32>) -> R<Projectiles> {
    let base = DATA_PROJ + 0x100 * alt as u64;
    let n = col(base + LEN, "data projectile count")?;
    let list = (0..n.max(0) as u64).map(|k| {
        let at = base + 4 * k;
        if col(at, "projectile present")? == 0 {
            return Ok(None);
        }
        Ok(Some(Projectile {
            tracks: col(at + 1, "ProjectileData+0x92 tracks")? != 0,
            spread: col(at + 2, "ProjectileData+0xbc TargetPosRandomRadius")? as i32,
            pull: col(at + 3, "ProjectileData+0xe7 PullTarget")? != 0,
            gid: col(DATA_PROJ_GID + 0x100 * alt as u64 + k, "ProjectileData GlobalID").unwrap_or(0) as u32,
            drawn: (0, 0),
        }))
    }).collect::<R<Vec<_>>>()?;
    let s = col(DATA_PROJ_HP + LEN, "data+0x64 HP step count")?;
    let hp_steps = (0..s.max(0) as u64).map(|i| col(DATA_PROJ_HP + i, "data+0x58 HP step").map(|v| v as i32))
        .collect::<R<Vec<_>>>()?;
    Ok(Projectiles { list, hp_steps, by_type })
}
