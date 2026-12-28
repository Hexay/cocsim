//! Copies of an attacking hero, such as the Cloning Cloak's Archer Queen. A copy ends up with only the given ability,
//! not the hero's items or abilities.
use super::birth::{def_gid, stage};
use super::hero::town_hall_percent;
use crate::char_ctor::{Born, w32};
use crate::image::{Image, Obj};
use crate::hero_kit::HeroKit;
use crate::hero_place::{hero_damage_percent, place_hero};
use crate::mem::{ADDR_MASK, Ptr, R};
use crate::modifier_ctor::AbilitySlot;
use crate::memory::Overlay;
use crate::troop_place::{GID_BASE, NEXT_ID, Place, add_object, place_combat_geared};

const LIST: u64 = 5;

/// The kit a character of `data` is built with: an attacking hero's.
pub(super) fn kit_of<'a>(img: &Image, overlay: &'a Overlay, p: &Place) -> Option<&'a HeroKit> {
    let gid = def_gid(img, p.data)?;
    overlay.kits.iter().find(|k| p.team == 0 && k.hero == gid)
}

/// The SpecialAbilityData GlobalIDs of the kit's items.
pub(super) fn item_abilities(kit: &HeroKit) -> impl Iterator<Item = u32> + '_ {
    kit.items.iter().flat_map(|i| i.abilities.iter().map(|a| a.0))
}

/// The factory, setLevel, setPosition, the add and combat_init of copy `b`; `order`: setLevel's abilities.
pub(super) fn place_copy(fr: &mut Image, overlay: &Overlay, b: &Born, p: &Place, kit: &HeroKit, mgr: Ptr,
                         slots: &[AbilitySlot], order: &mut Vec<Ptr>) -> R<()> {
    let p = Place { th_pct: town_hall_percent(overlay, kit), ..*p };
    let attack_speed = kit.items.iter().map(|i| i.attack_speed).sum();
    stage(fr, overlay, |c| {
        place_hero(c, b, &p, kit, slots, order)?;
        add_object(c, b.ch, mgr, NEXT_ID, GID_BASE)
    })?;
    stage(fr, overlay, |c| {
        place_combat_geared(c, b, Some(attack_speed))?;
        let pct = hero_damage_percent(c, &p)?;
        w32(c, b.combat + 0x4cc, pct)
    })
}

/// Removes the abilities in `order` ahead of giving the copy its one ability.
pub(super) fn clear_abilities(fr: &mut Image, objs: &mut Vec<(Ptr, u8)>, ch: Ptr, order: &[Ptr], given: Obj) {
    order.iter().for_each(|a| {
        fr.objs.remove(&(a & ADDR_MASK));
    });
    objs.retain(|o| !order.contains(&o.0));
    fr.synth.insert(ch | LIST, given);
}
