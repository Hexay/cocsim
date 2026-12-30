//! Battle commands run before their sub-step. A hero ability goes to the first attacking hero of that type, and a unit
//! ability (a siege machine's self-destruct) to every attacking unit of the type.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_shot::add_births;
use super::env_slow::apply_slows;
use super::grant::build_grants;
use super::spawn::{BornIn, build_spawns};
use super::kill_order::build_casts_deaths;
use super::pass::Entry;
use super::alloc::BirthAlloc;
use super::tally::{Tally, bytes, data_gid};
use crate::image::Image;
use crate::hero_ability::{hero_ability_command, unit_ability_command};
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::{Memory, Overlay};

/// The replay commands of one raid: sub-steps whose births rule R1 takes, hero abilities, and the commands that
/// create objects (pure mode builds them, birth.rs).
#[derive(Clone, Default)]
pub struct Commands {
    pub abilities: Vec<AbilityCmd>,
    pub places: Vec<super::birth::PlaceCmd>,
    /// the deployed squad troops' members at the avatar's levels (squad.rs)
    pub squads: Vec<crate::squad_place::Squad>,
    /// the commands' battle log writes (battle_log.rs)
    pub log: Vec<super::battle_log::LogCmd>,
    /// the defending Clan Castle's troops (war JSON `alliance_units`): (CharacterData gid, level index); names the
    /// CC bunker's slot data (bunker.rs)
    pub cc: Vec<(u32, i32)>,
    /// the attacker's Clan Castle troops, a dying siege's portal payload (portal.rs)
    pub payload: super::portal::Payload,
    /// The attacker's troop levels, used by abilities that release troops at the attacker's level.
    pub troops: Vec<(u32, i32)>,
    /// The Crafting Stations' ability lists.
    pub stations: Vec<super::station::Station>,
    /// Sub-steps of the commands that reveal hidden buildings and traps.
    pub reveal: Vec<u32>,
    /// the 7080 commands' objects by sub-step (replay `c`: "bu" buildings, "tr" traps), built by reveal.rs
    pub reveal_objs: Vec<(u32, serde_json::Value)>,
    /// the attacking heroes' kits, read by the hero deploys 7731 (hero.rs)
    pub kits: Vec<crate::hero_kit::HeroKit>,
    /// the battle driver's: the attacker's whole army, and the sub-step of command 7625 (battle_over.rs)
    pub army: super::battle_army::Army,
    pub surrender: Option<u32>,
}

pub(super) const HERO: u32 = 28;

/// A hero ability command 7060 or a unit's 7855: its client sub-step and the Hero / CharacterData global id.
#[derive(Clone, Copy)]
pub struct AbilityCmd {
    pub sub: u32,
    pub hero: u32,
}

/// The attacking characters of data `hero`, in list order.
pub(super) fn attackers(img: &Image, hero: u32) -> Vec<Entry> {
    let mut v: Vec<Entry> = img.objs.iter().filter(|(a, o)| o.pool == 0 && o.bytes.len() >= 0x190
            && data_gid(img, **a) == hero && o.bytes[0x18f] == 0)
        .map(|(a, o)| Entry { combat: *a, owner: *a, pool: 0, gid: u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()) })
        .filter(|e| {
            let hp = bytes(img, e.owner + 0x48, 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()) & ADDR_MASK);
            hp.and_then(|h| bytes(img, h + 0x14, 4)).is_some_and(|t| t == [0, 0, 0, 0])
        })
        .collect();
    v.sort_by_key(|e| (e.gid, e.owner));
    v
}

/// Runs the commands of sub-step `m` and returns the objects they create. A command that stops leaves the image
/// unchanged.
pub fn run_commands(img: &mut Image, m: u32, cmds: &Commands, overlay: &Overlay, tally: &mut Tally,
                    mut bb: CmdBirths) -> Vec<Ptr> {
    let mut built = Vec::new();
    for cmd in cmds.abilities.iter().filter(|c| c.sub == m) {
        let hero = cmd.hero / 1_000_000 == HERO;
        let on = attackers(img, cmd.hero);
        if on.is_empty() {
            tally.tick("hero ability command: no hero");
        }
        for e in on.iter().take(if hero { 1 } else { on.len() }) {
            built.extend(run_ability(img, e, hero, cmds, overlay, tally, &mut bb));
        }
    }
    built
}

/// One ability command on its character `e`: 7060 on a hero, else 7855.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_ability(img: &mut Image, e: &Entry, hero: bool, cmds: &Commands, overlay: &Overlay,
               tally: &mut Tally, bb: &mut CmdBirths) -> Vec<Ptr> {
    let mut env = BattleEnv::new(Memory::new(img, overlay, None));
    env.hp_t = Some(img);
    (env.births, env.recall_lists) = (true, true);
    (env.hit_casts, env.grants) = (Some(Vec::new()), Some(Vec::new()));
    let ran = if hero {
        env.attempt(|c| hero_ability_command(c, e.owner)).map(|what| format!("hero ability command: {what}"))
    } else {
        env.attempt(|c| unit_ability_command(c, e.owner)).map(|ran| format!("ability command 7855: {ran}"))
    };
    match ran {
        Ok(what) => tally.tick(&what),
        Err(err) => tally.abort(&err.0),
    }
    let writes = std::mem::take(&mut env.m.writes);
    let born = std::mem::take(&mut env.born);
    let slows = std::mem::take(&mut env.slows);
    let casts = env.hit_casts.take().unwrap_or_default();
    let (spawns, grants) = (std::mem::take(&mut env.spawns), env.grants.take().unwrap_or_default());
    let recalls = std::mem::take(&mut env.recalls);
    drop(env);
    add_births(img, born);
    super::recall::hand_over(img, recalls);
    // a hit's own words sit at addr | SHADOW (env_hit.rs); the command runs outside a pass, so lay them in
    for (a, b) in writes {
        img.poke(a & !SHADOW, b);
    }
    apply_slows(img, slows);
    let mut built = build_casts_deaths(img, casts, bb.al, overlay, tally);
    built.extend(build_grants(img, grants, bb.al, overlay, tally));
    built.extend(build_spawns(img, spawns, BornIn::Command, overlay, bb.al, &cmds.troops, tally));
    built
}

/// Where a pure run's commands build their objects (alloc.rs).
pub struct CmdBirths<'a> {
    pub al: &'a dyn BirthAlloc,
}
