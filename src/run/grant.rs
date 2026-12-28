//! Starts a deployed unit's abilities and builds abilities granted by activations. A newly granted ability first
//! updates on the next sub-step, whereas the game may update it in the same one.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_spell::build_casts;
use super::alloc::BirthAlloc;
use super::birth::{ability_list, def_gid, stage};
use super::spawn::{BornIn, build_spawns};
use super::tally::Tally;
use crate::check_spawning::Kid;
use crate::ability_grant::Grant;
use crate::ability_update::update;
use crate::hit_spell::HitCast;
use crate::memory::Memory;
use crate::char_ctor::{add_component, w8, w64};
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use crate::modifier_ctor::{MODIFIER, NewAbility, ability_ctor, priority};
use crate::memory::Overlay;

const ABILITY: u8 = 38;
const LIST: u64 = 5;
const OWNER_MODIFIER: u64 = 0x38 + 8 * MODIFIER;

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Runs the first update of each ability a deploy started. Returns the spell casts, ability grants and troop releases
/// it causes, such as a Phoenix's Egg.
fn start_updates(img: &mut Image, overlay: &Overlay, order: &[Ptr], tally: &mut Tally)
                            -> (Vec<HitCast>, Vec<Grant>, Vec<(Ptr, Kid)>) {
    let (mut casts, mut grants, mut spawns) = (Vec::new(), Vec::new(), Vec::new());
    for &ab in order {
        let t = img.clone();
        let got = {
            let mut env = BattleEnv::new(Memory::new(img, overlay, None));
            (env.births, env.hp_t, env.hit_casts, env.grants) = (true, Some(&t), Some(Vec::new()), Some(Vec::new()));
            env.attempt(|e| update(e, ab)).map(|()| {
                (std::mem::take(&mut env.m.writes), env.hit_casts.take().unwrap_or_default(),
                 env.grants.take().unwrap_or_default(), std::mem::take(&mut env.spawns))
            })
        };
        match got {
            Ok((w, c, g, k)) => {
                w.into_iter().filter(|(a, _)| a & SHADOW == 0).for_each(|(a, v)| {
                    img.poke(a, v);
                });
                casts.extend(c);
                grants.extend(g);
                spawns.extend(k);
            }
            Err(e) => tally.tick(&format!("ability start update: {}", e.0)),
        }
    }
    (casts, grants, spawns)
}

/// `start_updates` of deployed character `ch` (its AbilityList record), then its casts, grants and releases
/// (`troops`: the avatar's levels); returns the objects built.
#[allow(clippy::too_many_arguments)]
pub(super) fn start_deploy(img: &mut Image, ch: Ptr, al: &dyn BirthAlloc, overlay: &Overlay, troops: &[(u32, i32)],
                           tally: &mut Tally) -> Vec<Ptr> {
    let Some(list) = img.synth.get(&(ch | LIST)).filter(|o| o.bytes.len() >= 0x10) else { return Vec::new() };
    let n = (u32::from_le_bytes(list.bytes[0..4].try_into().unwrap()) as usize).min((list.bytes.len() - 0x10) / 8);
    let order: Vec<Ptr> = (0..n).map(|i| u64_at(&list.bytes, 0x10 + 8 * i)).collect();
    super::reflect::reserve_tables(img, overlay, &order);
    let (casts, grants, spawns) = start_updates(img, overlay, &order, tally);
    let mut born = build_casts(img, casts, al, overlay, tally);
    born.extend(build_grants(img, grants, al, overlay, tally));
    born.extend(build_spawns(img, spawns, BornIn::Command, overlay, al, troops, tally));
    born
}

/// Builds the sub-step's grants in order; returns the abilities built.
pub(super) fn build_grants(img: &mut Image, grants: Vec<Grant>, al: &dyn BirthAlloc, overlay: &Overlay,
                           tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    for g in grants {
        match grant(img, &g, al, overlay) {
            Ok(a) => {
                tally.tick("ability grant: built");
                born.push(a);
            }
            Err(e) => tally.tick(&format!("ability grant of {}: {}", g.gid, e.0)),
        }
    }
    born
}

/// The modifier of `ch` and its abilities in list order, from its AbilityList record (owner | 5); None without one.
pub(super) fn held(img: &Image, ch: Ptr) -> Option<(Ptr, Vec<Ptr>)> {
    img.synth.get(&(ch | LIST)).filter(|o| o.bytes.len() >= 0x10).map(|list| {
        let n = (u32::from_le_bytes(list.bytes[0..4].try_into().unwrap()) as usize).min((list.bytes.len() - 0x10) / 8);
        (u64_at(&list.bytes, 8), (0..n).map(|i| u64_at(&list.bytes, 0x10 + 8 * i)).collect())
    })
}

/// One grant's ability built on `g.to` (its modifier too when it has none); returns its address.
pub(super) fn grant(img: &mut Image, g: &Grant, al: &dyn BirthAlloc, overlay: &Overlay)
                    -> R<Ptr> {
    let held = held(img, g.to);
    let new_modifier = held.is_none();
    let (modifier, mut order): (Ptr, Vec<Ptr>) = match held {
        Some(v) => v,
        None => (al.word(g.to + OWNER_MODIFIER).map_or_else(|| missing("granted modifier (not recorded)"), Ok)?, Vec::new()),
    };
    // The replaced ability is removed first, because the new one may reuse its slot.
    let gone = order.iter().position(|a| g.replace && ability_gid(img, *a) == Some(g.gid)).map(|i| order.remove(i));
    let Some(slot) = al.granted(img, g.gid) else { return missing("no birth record of the granted ability") };
    let word = |a: Ptr| al.word(a).map_or_else(|| missing("granted ability heap word (no recorded birth)"), Ok);
    let Some(row) = al.row(slot.at, g.gid, g.lvl) else { return missing("level row of a granted ability") };
    let mut fr = img.clone();
    let len = al.len(ABILITY);
    gone.iter().for_each(|a| {
        fr.objs.remove(a);
    });
    fr.objs.insert(slot.at, Obj { pool: ABILITY, bytes: vec![0; len] });
    let mut at = order.len();
    stage(&mut fr, overlay, |c| {
        if new_modifier {
            add_component(c, g.to, modifier, MODIFIER)?;
        }
        if g.by_spell {
            w8(c, slot.at + 0xcb, 1)?;
        }
        let new = NewAbility { at: slot.at, data: slot.data, row, lvl: g.lvl };
        ability_ctor(c, &new, g.to, modifier, &word)?;
        if g.source != 0 {
            w64(c, slot.at + 0x20, g.source)?;
        }
        let pri = priority(c, slot.data)?;
        for (i, &a) in order.iter().enumerate() {
            let d = c.ptr(a, 0x10, "ability+0x10 data")?;
            if priority(c, d)? < pri {
                at = i;
                break;
            }
        }
        Ok(())
    })?;
    order.insert(at, slot.at);
    fr.synth.insert(g.to | LIST, ability_list(modifier, &order));
    *img = fr;
    Ok(slot.at)
}

/// The SpecialAbilityData GlobalID of ability `a`.
fn ability_gid(img: &Image, a: Ptr) -> Option<u32> {
    def_gid(img, u64_at(&img.objs.get(&a).filter(|o| o.bytes.len() >= 0x18)?.bytes, 0x10) & ADDR_MASK)
}
