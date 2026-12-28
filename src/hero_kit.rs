//! What the attacker brings to a hero deploy: equipment, alternate mode and pet.
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct KitItem {
    /// item +0x120 HitPoints
    pub hp: i32,
    /// item +0x110 Speed
    pub speed: i32,
    /// item +0x140 AttackSpeedPercentage (combat_init → combat +0x474)
    pub attack_speed: i32,
    /// (SpecialAbilityData gid, level) of item +0xd0 / +0xe0, then +0xf0 / +0x100
    pub abilities: Vec<(u32, i32)>,
}

#[derive(Clone, Debug, Default)]
pub struct HeroKit {
    pub hero: u32,
    /// the avatar's hero mode (1 = alt)
    pub mode: i32,
    pub items: Vec<KitItem>,
    /// (pet CharacterData gid, level index)
    pub pet: Option<(u32, i32)>,
    /// The attacker's Town Hall level row, for stats that scale with it.
    pub town_hall: i32,
}

fn int(v: &Value) -> Option<i32> {
    v.as_i64().map(|x| x as i32)
}

fn item(v: &Value) -> Option<KitItem> {
    let abilities = v[5].as_array()?.iter().filter_map(|a| Some((a[0].as_u64()? as u32, int(&a[1])?))).collect();
    Some(KitItem { hp: int(&v[2])?, speed: int(&v[3])?, attack_speed: int(&v[4])?, abilities })
}

/// The `kits` rows of the windows JSON.
pub fn kits(v: &Value) -> Vec<HeroKit> {
    v.as_array().into_iter().flatten().filter_map(|k| Some(HeroKit {
        hero: k["hero"].as_u64()? as u32,
        mode: int(&k["mode"]).unwrap_or(0),
        items: k["items"].as_array().into_iter().flatten().filter_map(item).collect(),
        pet: k["pet"].as_array().and_then(|p| Some((p.first()?.as_u64()? as u32, int(p.get(1)?)?))),
        town_hall: int(&k["town_hall"]).unwrap_or(0),
    })).collect()
}
