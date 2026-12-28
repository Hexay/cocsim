//! Deploys a hero with its equipment, abilities and mode, followed by its pet.
use super::bunker::{jumper, start_leap};
use super::char_ctor::{Born, add_component, cdata, character_ctor, clevel, w8, w32, w64};
use super::hero_kit::HeroKit;
use super::mem::{Mem, Ptr, R, missing};
use super::modifier_ctor::{AbilitySlot, add_all, create_modifier, start_abilities};
use super::troop_place::{GID_BASE, NEXT_ID, Place, add_object, place_troop, set_position};

const MODIFIER: u64 = 19;
/// CharacterData +0x408 ItemSlotCount: the item arrays' reserve
const ITEM_SLOTS: u64 = 0x408;
const HAS_ALT: u64 = 0x559;
const ALT_FLYING: u64 = 0x55a;
const FLYING: u64 = 0x230;
/// Pet data offset of the leash length, with spawn delay and carrying master further on.
const LEASH: u64 = 0x450;
const SPAWN_DELAY: u64 = 0x454;
const CARRIES_MASTER: u64 = 0x478;
/// the carried hero's spawn delay and a jumper's leap time
const CARRIED_DELAY: i32 = 3_600_000;

/// The attacker's Town Hall scaling percentage, or None when the data does not scale.
fn th_percent(c: &mut impl Mem, p: &Place) -> R<Option<i32>> {
    if cdata(c, p.data, 0x318, "CharacterData +0x318 ScaleByTH")? == 0 {
        return Ok(None);
    }
    p.th_pct.map_or_else(|| missing("ScaleByTH: no attacker town hall"), |v| Ok(Some(v)))
}

/// combat_init's percent (combat +0x4cc) for this hero: ScaleByTHPercent (at least 1) under ScaleByTH, else 100.
pub fn hero_damage_percent(c: &mut impl Mem, p: &Place) -> R<i32> {
    Ok(th_percent(c, p)?.map_or(100, |v| if v < 2 { 1 } else { v }))
}

/// The kit's gear abilities in setLevel's order (each item's +0xd0 row, then +0xf0).
fn gear_abilities(kit: &HeroKit) -> impl Iterator<Item = (u32, i32)> + '_ {
    kit.items.iter().flat_map(|i| i.abilities.iter().copied())
}

/// The items' arrays: +0x200 item data / +0x210 levels (heap, reserved for ItemSlotCount by the ctor's setLevel),
/// counts +0x20c / +0x21c.
fn item_arrays(c: &mut impl Mem, b: &Born, data: Ptr, n: i32) -> R<()> {
    let slots = cdata(c, data, ITEM_SLOTS, "CharacterData +0x408 ItemSlotCount")? as i32;
    if n > slots {
        return missing("unsupported growth of an array past ItemSlotCount items");
    }
    for off in [0x200, 0x210] {
        w64(c, b.ch + off, b.addr(b.ch + off)?)?;
        w32(c, b.ch + off + 8, slots)?;
        w32(c, b.ch + off + 0xc, n)?;
    }
    Ok(())
}

/// `order` collects the hero's abilities.
fn set_level(c: &mut impl Mem, b: &Born, p: &Place, kit: &HeroKit, slots: &[AbilitySlot], order: &mut Vec<Ptr>)
             -> R<()> {
    let data = p.data;
    let count = cdata(c, data, 0xc8, "CharacterData +0xc8 level count")? as i32;
    let lvl = p.lvl.min(count - 1).max(0);
    w32(c, b.ch + 0x140, lvl)?;
    item_arrays(c, b, data, kit.items.len() as i32)?;
    let mut hp = clevel(c, data, 0x168, lvl, "CharacterData +0x168 Hitpoints")? as i32;
    hp += kit.items.iter().map(|i| i.hp).sum::<i32>();
    if let Some(pct) = th_percent(c, p)? {
        let v = pct.wrapping_mul(hp);
        hp = if v < 200 { 1 } else { v / 100 };
    }
    for off in [0x18, 0x1c, 0x20] {
        w32(c, b.hp + off, hp * 100)?;
    }
    w64(c, b.hp + 0x48, b.addr(b.hp + 0x48)?)?;
    w64(c, b.hp + 0x50, b.addr(b.hp + 0x50)?)?;
    w64(c, b.combat + 0x18, b.addr(b.combat + 0x18)?)?;
    let modifier = b.addr(b.ch + 0x38 + 8 * MODIFIER)?;
    let own = clevel(c, data, 0x3d0, lvl, "CharacterData +0x3d0 SpecialAbilitiesLevel")? != 0;
    if own {
        *order = create_modifier(c, b, data, lvl, slots)?;
    }
    // Any equipped item creates the modifier. Abilities from construction are cleared unless this level has its own.
    if gear_abilities(kit).next().is_some() {
        if !own {
            add_component(c, b.ch, modifier, MODIFIER)?;
        }
        add_all(c, b, modifier, gear_abilities(kit), slots, order)?;
    }
    let alt = kit.mode == 1 && cdata(c, data, HAS_ALT, "HeroData +0x559 HasAltMode")? != 0;
    let fly = cdata(c, data, if alt { ALT_FLYING } else { FLYING }, "no HeroData flying word")? != 0;
    w8(c, b.ch + 0x190, fly as u8)?;
    w8(c, b.mov + 0x199, fly as u8)?;
    if cdata(c, data, 0x29c, "CharacterData +0x29c")? > 0 {
        w32(c, b.ch + 0x180, 2000)?;
    }
    let speed = cdata(c, data, 0x220, "CharacterData +0x220 Speed")? as i32 + kit.items.iter().map(|i| i.speed).sum::<i32>();
    w32(c, b.mov + 0x18 + 0x88, (speed << 4) / 1000)?;
    w64(c, b.mov + 0x170, b.addr(b.mov + 0x170)?)?;
    if cdata(c, data, 0x134, "CharacterData +0x134 BunkerTroops")? != 0 {
        return missing("unsupported bunker fill of a hero");
    }
    Ok(())
}

/// The first half of the deploy. The caller orders the abilities in `order` before calling `add_hero`.
pub fn place_hero(c: &mut impl Mem, b: &Born, p: &Place, kit: &HeroKit, slots: &[AbilitySlot], order: &mut Vec<Ptr>)
                  -> R<()> {
    character_ctor(c, b, p.data, p.level)?;
    set_level(c, b, p, kit, slots, order)?;
    set_position(c, b, p)
}

/// Returns whether the hero is a jumper, which then picks its target after combat setup.
pub fn add_hero(c: &mut impl Mem, b: &Born, p: &Place, mgr: Ptr) -> R<bool> {
    let jumper = jumper(c, p.data)?;
    if jumper {
        start_leap(c, b.ch, CARRIED_DELAY)?;
    }
    add_object(c, b.ch, mgr, NEXT_ID, GID_BASE)?;
    Ok(jumper)
}

/// The hero's pet `pb` (after the hero's add): the troop placement's ctor / setLevel / setPosition / add (`p` with
/// `release`: no deploy jumper check, no ability start), the spawn delay, the master link. The driver lays the
/// modifier's list, then `start_pet`.
pub fn place_pet(c: &mut impl Mem, pb: &Born, p: &Place, hero: Ptr, mgr: Ptr, slots: &[AbilitySlot],
                 order: &mut Vec<Ptr>) -> R<()> {
    place_troop(c, pb, p, mgr, slots, order)?;
    if cdata(c, p.data, CARRIES_MASTER, "PetData +0x478 CarriesMaster")? != 0 {
        spawn_delay(c, hero, CARRIED_DELAY)?;
    } else {
        let d = cdata(c, p.data, SPAWN_DELAY, "PetData +0x454 SpawnDelay")? as i32;
        spawn_delay(c, pb.ch, d)?;
    }
    let leash = cdata(c, p.data, LEASH, "PetData +0x450 LeashLength")? as i32;
    set_master(c, pb, hero, leash)
}

/// Returns whether the pet is a jumper, which then picks its target after combat setup.
pub fn start_pet(c: &mut impl Mem, pb: &Born, p: &Place, order: &[Ptr]) -> R<bool> {
    let jumper = jumper(c, p.data)?;
    if jumper {
        start_leap(c, pb.ch, CARRIED_DELAY)?;
    }
    start_abilities(c, order)?;
    Ok(jumper)
}

pub fn spawn_delay(c: &mut impl Mem, ch: Ptr, ms: i32) -> R<()> {
    w32(c, ch + 0x144, ms)?;
    if ms > 0 {
        w8(c, ch + 0x18d, 1)?;
    }
    Ok(())
}

fn set_master(c: &mut impl Mem, pb: &Born, hero: Ptr, leash: i32) -> R<()> {
    w64(c, pb.combat + 0x498, hero)?;
    if c.ptr(hero, 0x128, "char+0x128 pets")? == 0 {
        w64(c, hero + 0x128, pb.addr(hero + 0x128)?)?;
    }
    w32(c, pb.combat + 0x32c, leash)
}
