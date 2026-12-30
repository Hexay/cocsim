//! The short sub-step update that runs every 16 ms, visiting objects in the game's order.
use super::clocks::{self, ClockLists};
use super::env::BattleEnv;
use super::groups::Groups;
use super::own::{self, Field};
use super::pass::{Entry, Step, order};
use super::pass_order::{characters, entries, structures};
use super::tally::{Tally, bytes};
use crate::writes::{Cover, Writes};
use crate::image::Image;
use crate::mem::{ADDR_MASK, Ptr};
use crate::unit_lists::Row;
use crate::ability_boost::ability_subtick_boost;
use crate::move_step::{move_substep, sync_position};
use crate::memory::{Memory, data_ctx};
use super::env_fire::LOGIC_SPELL;
use super::stage::{At, Summoner, cast_spells, slots, stage_build, walk_shot, walk_spells};
use std::cell::OnceCell;
use crate::subtick::{self, Weapon, subtick};
use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};

/// The sub-step's lists: list 1 characters with their movement, list-0 combats (buildings, traps), list 2.
pub struct Lists {
    pub combats: Vec<Entry>,
    pub movers: Vec<Entry>,
    pub owners: Vec<Entry>,
    pub projectiles: Vec<Entry>,
    pub spells: Vec<Entry>,
    pub clocks: ClockLists,
}

/// Objects of one pool by (gid, address): the client's list (creation) order.
pub(super) fn by_gid(img: &Image, pool: u8, min_len: usize) -> Vec<Entry> {
    let mut v: Vec<Entry> = img.objs.of_pool(pool).filter(|(_, o)| o.bytes.len() >= min_len)
        .map(|(a, o)| Entry { combat: *a, owner: *a, pool, gid: gid(&o.bytes) }).collect();
    v.sort_by_key(|e| (e.gid, e.combat));
    v
}

fn gid(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[0x30..0x34].try_into().unwrap())
}

/// The characters with a movement component, by GlobalID.
fn read_movers(img: &Image) -> Vec<Row> {
    let mut v: Vec<Row> = img.objs.of_pool(0).filter(|(_, o)| o.bytes.len() >= 0x60 && o.bytes[0x34] & 0x10 != 0)
        .map(|(a, o)| (u64::from_le_bytes(o.bytes[0x58..0x60].try_into().unwrap()) & ADDR_MASK, *a, 0, gid(&o.bytes)))
        .filter(|(mov, ..)| img.objs.contains_key(mov)).collect();
    v.sort_by_key(|&(_, a, _, gid)| (gid, a));
    v
}

pub fn lists(img: &Image) -> Lists {
    let combats = order(img);
    let movers = entries(img.units().movers.get_or_init(|| read_movers(img)));
    let owners = movers.iter().map(|m| Entry { combat: m.owner, ..*m }).collect();
    Lists { combats, movers, owners, projectiles: by_gid(img, 1, 0x2c8), spells: by_gid(img, LOGIC_SPELL, 0x1c0),
            clocks: clocks::lists(img) }
}

#[derive(Default)]
pub struct SubOut {
    pub writes: Writes,
    pub ran: HashSet<Ptr>,
    /// paths and wall lists planned this sub-step
    pub laid: Vec<super::env_move::Laid>,
    /// status-list adds (env_slow.rs apply_slows)
    pub slows: Vec<super::env_slow::SlowAdd>,
    /// spells cast by projectiles
    pub casts: Vec<crate::hit_spell::HitCast>,
    /// troop summons from spells
    pub summons: Vec<crate::spell_summon::Summon>,
    /// recalled units
    pub recalls: Vec<super::recall::RecallOp>,
    /// projectiles created this sub-step, in order
    pub born: Vec<Vec<u8>>,
    /// planned children as (parent, child)
    pub spawns: Vec<(Ptr, crate::check_spawning::Kid)>,
    /// characters in the order they died (death.rs `in_kill_order`)
    pub kills: Vec<Ptr>,
    /// abilities granted by activations
    pub grants: Vec<crate::ability_grant::Grant>,
    /// the state including the newly summoned children
    pub rebased: Option<Image>,
}

fn unseed(env: &mut BattleEnv, base: Ptr, t: &'static [Field]) {
    for b in own::owned_bytes_of(t) {
        env.m.writes.remove(base + b);
    }
}

/// One stage on one object; a stop is tallied and its words go back to t + 1.
pub(super) fn stage(env: &mut BattleEnv, tally: &mut Tally, ran: &mut HashSet<Ptr>, e: &Entry, tag: &'static str,
         unown: &[(Ptr, &'static [Field])], f: impl FnOnce(&mut BattleEnv) -> crate::mem::R<()>) {
    match env.attempt(f) {
        Ok(()) => {
            ran.insert(e.combat);
        }
        Err(m) => {
            tally.tick(&format!("sub-step {tag} stopped on a missing input"));
            let why: String = m.0.chars().map(|ch| if ch.is_ascii_digit() { 'N' } else { ch }).collect();
            tally.tick(&format!("sub-step {tag} stop: {why}"));
            tally.abort(&m.0);
            for (base, t) in unown {
                unseed(env, *base, t);
            }
        }
    }
}

/// Runs 2a (characters: combat sub-tick, move, position sync), 2c (building / trap combat sub-tick), 2d
/// (projectiles); 2b spells, the turret slew and list 8 are copied.
pub(super) fn run_substep(s: &Step, l: &Lists, tally: &mut Tally, groups: &Groups, summoner: &mut Summoner) -> SubOut {
    // the image after each stage's births: 2a, 2b per spell, 2d per projectile
    let (moved_to, walked, shot) = (OnceCell::new(), OnceCell::new(), slots(l.projectiles.len()));
    let mut env = BattleEnv::new(Memory::new(s.t1, s.overlay, None));
    env.hp_t = Some(s.img_t);
    env.t1 = Some(s.t1);
    (env.hit_casts, env.grants) = (Some(Vec::new()), Some(Vec::new()));
    (env.births, env.recall_lists) = (true, true);
    let logic = s.tick & 3 == 0;
    groups.seed(s.t1, &mut env.m.writes);
    let mut ran = HashSet::with_capacity_and_hasher(2 * l.clocks.buildings.len() + 8 * l.owners.len(), Default::default());
    let combat_of: HashMap<Ptr, Entry> = l.combats.iter().map(|e| (e.owner, *e)).collect();
    let units = s.t1.units();
    let contexts = units.contexts.get_or_init(|| {
        let mut m = Memory::new(s.t1, s.overlay, None);
        l.combats.iter().map(|e| {
            m.data = data_ctx(s.t1, e.combat);
            (e.combat, (m.data, Weapon::read(&mut m, e.combat).ok()))
        }).collect()
    });
    let tick_combat =|env: &mut BattleEnv, tally: &mut Tally, ran: &mut HashSet<Ptr>, e: &Entry| {
        let (data, weapon) = contexts.get(&e.combat).copied().unwrap_or_else(|| (data_ctx(s.t1, e.combat), None));
        if weapon.is_some_and(|w| subtick::idle(env, e.combat, w)) {
            ran.insert(e.combat);
            return;
        }
        env.m.data = data;
        stage(env, tally, ran, e, "combat sub-tick", &[(e.combat, own::SUB_COMBAT_FIELDS)], |c| subtick(c, e.combat));
        env.m.data = None;
    };
    env.grid_stale = true;
    for (o, m) in characters(l, s.t1) {
        if let Some(c) = combat_of.get(&o.owner) {
            tick_combat(&mut env, tally, &mut ran, c);
        }
        if let Some(m) = m {
            let unown = [(m.combat, own::MOVE_FIELDS), (o.combat, own::CHAR_FIELDS)];
            stage(&mut env, tally, &mut ran, m, "movement step", &unown, |c| {
                move_substep(c, m.combat)?;
                sync_position(c, o.owner, m.combat)
            });
        }
        clocks::abilities(&mut env, s, tally, &mut ran, &l.clocks, o.owner);
        if let Err(e) = env.attempt(|c| ability_subtick_boost(c, o.owner, logic)) {
            tally.lost("ability boost", &e.0);
        }
        clocks::auras(&mut env, s, tally, &mut ran, o.owner);
    }
    env.grid_stale = false;
    stage_build(&mut env, summoner, At::Moves, &moved_to, tally);
    let mut spells = l.spells.clone();
    spells.extend(moved_to.get().map(|n| cast_spells(n, s.t1)).unwrap_or_default());
    walk_spells(&mut env, tally, &mut ran, &spells, walked.get_or_init(|| slots(spells.len())), summoner);
    for (c, armed) in structures(l) {
        if armed {
            tick_combat(&mut env, tally, &mut ran, c);
        }
        clocks::abilities(&mut env, s, tally, &mut ran, &l.clocks, c.owner);
        clocks::ability_updates(&mut env, tally, &mut ran, &l.clocks, c.owner);
        clocks::slew(&mut env, s, tally, &mut ran, c);
    }
    for (i, p) in l.projectiles.iter().enumerate() {
        walk_shot(&mut env, tally, &mut ran, p, &shot[i], summoner);
    }
    super::newborn_shot::first_steps(&mut env, tally);
    clocks::rest(&mut env, tally, &mut ran, &l.clocks);
    for (o, m) in l.owners.iter().zip(&l.movers) {
        if ran.contains(&m.combat) {
            ran.insert(o.combat);
        }
    }
    tally.fallbacks(&std::mem::take(&mut env.fallbacks));
    let mut writes = std::mem::take(&mut env.m.writes);
    retag(s.t1, &l.combats, &mut writes);
    let out = SubOut { writes, ran, laid: std::mem::take(&mut env.laid), slows: std::mem::take(&mut env.slows),
                       casts: env.hit_casts.take().unwrap_or_default(), summons: std::mem::take(&mut env.summons),
                       recalls: std::mem::take(&mut env.recalls), kills: std::mem::take(&mut env.kills),
                       born: std::mem::take(&mut env.born), spawns: std::mem::take(&mut env.spawns),
                       grants: env.grants.take().unwrap_or_default(), rebased: None };
    drop(env);
    let stages = std::iter::once(moved_to).chain(walked.into_inner().unwrap_or_default()).chain(shot);
    SubOut { rebased: stages.filter_map(OnceCell::into_inner).last(), ..out }
}

/// Pointer words the sub-tick wrote (+0x338) get t + 1's tag byte back when the 56-bit address matches.
fn retag(t1: &Image, list: &[Entry], writes: &mut Writes) {
    for e in list {
        for (off, _) in own::instances_of(own::SUB_COMBAT_FIELDS).filter(|f| f.1 == 8) {
            let a = e.combat + off;
            let Cover::All(p) = writes.cover(a, 8) else { continue };
            let Some(c) = bytes(t1, a, 8) else { continue };
            let p = p.to_le_bytes();
            if p[..7] == c[..7] && p[7] != c[7] {
                writes.insert(a + 7, c[7]);
            }
        }
    }
}
