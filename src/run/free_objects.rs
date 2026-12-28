//! Frees spent objects on logic sub-steps, along with their components, abilities and records.
use super::env_hit::SHADOW;
use super::tally::Tally;
use crate::image::{Image, Obj};
use crate::spell_summon::Summon;
use crate::dead_removal::{building_spent, character_spent, projectile_spent, spell_spent, trap_spent};
use crate::mem::{ADDR_MASK, Ptr, R};
use crate::memory::{Memory, Overlay};
use crate::writes::Writes;
use std::collections::HashSet;

const CHARACTER: u8 = 0;
const PROJECTILE: u8 = 1;
const TRAP: u8 = 2;
const BUILDING: u8 = 3;
const SPELL: u8 = 35;
const ABILITY: u8 = 38;
/// Index of the Town Hall data rows, used to look up trap counts.
const TOWN_HALL: u32 = 14_000_000;
const TH_TRAPS: u64 = 0x78_0000;
/// An aura spell held by a character or ability. It never expires on its own and is removed only by its holder.
fn held_spell(o: &Obj) -> bool {
    o.pool == SPELL && o.bytes.get(0x161) == Some(&0)
}

/// The spells currently held by a character or an ability.
pub(super) fn held_auras(img: &Image) -> HashSet<Ptr> {
    let holders = [(CHARACTER, &[0x1b0, 0x1c8][..]), (ABILITY, &[0x28])];
    holders.into_iter().flat_map(|(pool, words)| {
        img.objs.of_pool(pool).flat_map(|(_, o)| words.iter().map(|&w| u64_at(&o.bytes, w)))
    }).filter(|a| *a != 0 && img.objs.get(a).is_some_and(held_spell)).collect()
}

/// Removes held spells whose holder dropped them this sub-step. `before` is `held_auras` at its start.
pub(super) fn free_dropped(img: &mut Image, before: &HashSet<Ptr>, tally: &mut Tally) {
    let now = held_auras(img);
    for a in before.difference(&now) {
        if img.objs.get(a).is_some_and(held_spell) {
            img.objs.remove(a);
            tally.tick("freed held spell");
        }
    }
}

/// The run's objects 3a removes in logic sub-step `m`.
pub(super) fn spent(img: &Image, overlay: &Overlay, writes: &Writes, tally: &mut Tally) -> Vec<Ptr> {
    let mut env = Memory::new(img, overlay, None);
    env.writes = writes.clone();
    let mut out = Vec::new();
    for (&a, o) in img.objs.of_pools(&[CHARACTER, PROJECTILE, SPELL, BUILDING, TRAP]) {
        let test: R<bool> = match o.pool {
            CHARACTER => character_spent(&mut env, a),
            PROJECTILE => projectile_spent(&mut env, a),
            SPELL => spell_spent(&mut env, a),
            BUILDING => building_spent(&mut env, a),
            TRAP => trap_spent(&mut env, a, over_limit(img, overlay, o)),
            _ => continue,
        };
        match test {
            Ok(true) => out.push(a),
            Ok(false) => {}
            Err(e) => tally.lost(&format!("free pool {}", o.pool), &e.0),
        }
    }
    out.iter().for_each(|_| tally.tick("freed object"));
    out
}

/// The spells of `made` (built for the stage's casts of a logic sub-step) that this sub-step's 3a already frees are
/// removed; returns the rest of `made`.
pub(super) fn drop_spent(img: &mut Image, overlay: &Overlay, made: Vec<Ptr>) -> Vec<Ptr> {
    let gone: Vec<Ptr> = {
        let mut env = Memory::new(img, overlay, None);
        made.iter().copied().filter(|a| img.objs.get(a).is_some_and(|o| o.pool == SPELL))
            .filter(|&a| spell_spent(&mut env, a) == Ok(true)).collect()
    };
    gone.iter().for_each(|a| {
        img.objs.remove(a);
    });
    made.into_iter().filter(|a| !gone.contains(a)).collect()
}

/// Whether the base holds more traps of this kind than its Town Hall level allows.
fn over_limit(img: &Image, overlay: &Overlay, o: &Obj) -> Option<bool> {
    let data = u64_at(&o.bytes, 0x18);
    let gid = super::birth::def_gid(img, data)?;
    let th = overlay.home_town_hall?;
    // a trap without a count in the table (an event's) has a limit of 0
    let allowed = overlay.bdata.get(&(TOWN_HALL + th as u32))?.get(&(TH_TRAPS + (gid % 1_000_000) as u64)).copied().unwrap_or(0);
    let present = img.objs.values().filter(|t| t.pool == TRAP && u64_at(&t.bytes, 0x18) == data).count() as i64;
    Some(present > allowed)
}

/// Temporarily restores removed spells that `summons` still reads, since their children are built after the pass.
pub(super) fn summoning(img: &Image, writes: &Writes, removed: &[Ptr], summons: &[Summon])
                        -> Vec<(Ptr, Obj)> {
    let mut out: Vec<(Ptr, Obj)> = Vec::new();
    for s in summons.iter().map(|p| p.spell).filter(|s| removed.contains(s)) {
        let Some(o) = img.objs.get(&s).filter(|_| !out.iter().any(|(a, _)| *a == s)) else { continue };
        let mut o = o.clone();
        for (a, b) in writes.iter().filter(|(a, _)| *a & SHADOW == 0) {
            if let Some(i) = (a & ADDR_MASK).checked_sub(s).filter(|i| (*i as usize) < o.bytes.len()) {
                o.bytes[i as usize] = b;
            }
        }
        out.push((s, o));
    }
    out
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 8).map_or(0, |s| u64::from_le_bytes(s.try_into().unwrap()) & ADDR_MASK)
}

/// The components and abilities that belong to `obj`.
fn parts(img: &Image, obj: Ptr) -> Vec<Ptr> {
    let Some(o) = img.objs.get(&obj) else { return Vec::new() };
    let mut parts: Vec<Ptr> = (0..25).map(|t| u64_at(&o.bytes, 0x38 + 8 * t))
        .filter(|a| *a != 0 && *a != obj && img.objs.get(a).is_some_and(|c| u64_at(&c.bytes, 8) == obj)).collect();
    parts.extend(img.objs.iter().filter(|(_, c)| c.pool == ABILITY && u64_at(&c.bytes, 0x38) == obj).map(|(a, _)| *a));
    parts
}

/// Removes the parts and records of a removed object.
pub(super) fn remove_parts(img: &mut Image, obj: Ptr, before: &Image) {
    let Some(o) = before.objs.get(&obj) else { return };
    let mov = u64_at(&o.bytes, 0x58);
    for p in parts(before, obj) {
        img.objs.remove(&p);
    }
    // A removed character frees its summon list.
    let list = u64_at(&o.bytes, super::summon_list::LIST as usize);
    if o.pool == CHARACTER && img.objs.get(&list).is_some_and(|b| b.pool == super::env_shot::RUN_HEAP) {
        img.objs.remove(&list);
    }
    img.objs.remove(&obj);
    img.synth.retain(|k, _| { let base = k & !7; base != obj && (mov == 0 || base != mov) });
}
