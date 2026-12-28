//! Chain attacks (Electro Dragon): creating a chain on a hit and stepping its hops.
use super::ability::{ability_damage, immunity_check};
use super::bucket::prefer_helper;
pub use super::chain_columns::{chain_distance, keeps_original};
use super::chain_columns::{allows_multiple, column, status_flag, status_values};
use super::spell_status::hit_status;
use super::mem::{Ptr, R, missing};
use super::chain_pick::hop_pick;
use super::object::{hitpoint_getter, modifier_lookup};
use super::pierce_victim::pierce_group_limit;
use super::barrier::barrier_radius;
use super::projectile_land::ProjCalls;
use super::strike::{class_pair, multipliers, shot_damage};
use super::target_tests::is_hero;

const COUNT: u64 = 0x490;
const ALLOCATED: u64 = 0x48c;
const DT: i32 = 64;

/// One chain object; field comments give the client offset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chain {
    /// Struck objects in hop order. Forgotten objects are nulled and an empty list means inactive.
    pub hits: Vec<Ptr>,
    /// Hit counts for the character groups that have a pierce limit.
    pub groups: Vec<(i32, i32)>,
    pub depth: i32,
    pub factor: i32,
    /// +0x38: the first hit-list entry not hopped from yet
    pub frontier: i32,
    pub distance: i32,
    pub damage0: i32,
    pub damage: i32,
    pub reduction: i32,
    pub delay: i32,
    pub countdown: i32,
    /// +0x54: ChainAttackKeepOriginalDamageForInitialHit (reduce after the hop, no class / hero percent)
    pub keep_first: bool,
    pub class: Ptr,
    pub class_pct: i32,
    /// +0x55 / +0x58 / +0x5c / +0x60: each hop stuns (ms) and slows (ms, percent)
    pub status: Option<(i32, i32, i32)>,
}

pub trait ChainCalls: ProjCalls {
    fn hop_candidates(&mut self, combat: Ptr) -> R<Vec<Ptr>>;
    /// The combat's live chains (as many as +0x490), out of the host until `put_chains`.
    fn take_chains(&mut self, combat: Ptr) -> R<Vec<Chain>>;
    fn put_chains(&mut self, combat: Ptr, chains: Vec<Chain>);
    /// A host may roll back a stopped hit on its own.
    fn hop_hit(&mut self, hp: Ptr, dmg: i32, src_gid: i32, src: Ptr) -> R<()>;
}

/// An active ability can override the extra damage class and percent.
fn plain(c: &mut impl ChainCalls, combat: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x2e)? {
        return missing("unsupported chain ability override (property=0x2e)");
    }
    Ok(())
}

/// Every chain steps 64 ms, last first. An ended chain swaps with the last and is dropped.
pub fn hops(c: &mut impl ChainCalls, combat: Ptr) -> R<()> {
    let mut chains = c.take_chains(combat)?;
    let r = hops_on(c, combat, &mut chains);
    c.put_chains(combat, chains);
    r
}

fn hops_on(c: &mut impl ChainCalls, combat: Ptr, chains: &mut Vec<Chain>) -> R<()> {
    for i in (0..chains.len()).rev() {
        step(c, combat, &mut chains[i], DT)?;
        if chains[i].hits.is_empty() {
            chains.swap_remove(i);
            c.set_i32(combat, COUNT, chains.len() as i32, "no +0x490 chains word")?;
        }
    }
    Ok(())
}

/// The chain is priced from the direct strike's damage before the class percentage, or from the ability's damage when
/// the initial hit keeps its own.
pub fn chain_hit(c: &mut impl ChainCalls, combat: Ptr, t: Ptr) -> R<()> {
    plain(c, combat)?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let keep = keeps_original(c, combat)?;
    let mods = modifier_lookup(c, owner)?;
    let d = if keep && mods != 0 && immunity_check(c, mods, 4)? {
        ability_damage(c, mods)?
    } else {
        let d = shot_damage(c, combat, owner, t)?;
        multipliers(c, combat, d, t)?
    };
    let multiple = allows_multiple(c, combat)?;
    let mut chains = c.take_chains(combat)?;
    let r = create(c, combat, t, d, multiple, keep, &mut chains).and_then(|i| step(c, combat, &mut chains[i], DT));
    c.put_chains(combat, chains);
    r
}

/// Returns the new chain's index. Each value can be overridden by an ability.
fn create(c: &mut impl ChainCalls, combat: Ptr, t: Ptr, damage: i32, multiple: bool, keep: bool,
          chains: &mut Vec<Chain>) -> R<usize> {
    chains.truncate(if multiple { 7 } else { 0 });
    let allocated = c.i32(combat, ALLOCATED, "combat+0x48c chains allocated")?;
    if chains.len() as i32 >= allocated {
        c.set_i32(combat, ALLOCATED, allocated.wrapping_add(1), "no +0x48c allocated chains word")?;
    }
    let status = if status_flag(c, combat)? { Some(status_values(c, combat)?) } else { None };
    let delay = column(c, combat, 0x1fc, 0x198, "data+0x1fc ChainAttackDelay")?;
    let (class, class_pct) = class_pair(c, combat)?;
    let mut ch = Chain {
        hits: vec![t], depth: column(c, combat, 0x1f0, 0x190, "data+0x1f0 ChainAttackDepth")?,
        factor: column(c, combat, 0x1f4, 0x194, "data+0x1f4 ChainAttackFactor")?, frontier: 0,
        distance: chain_distance(c, combat)?, damage0: damage, damage,
        reduction: column(c, combat, 0x1f8, 0x19c, "data+0x1f8 ChainAttackDamageReductionPercent")?, delay,
        countdown: delay.wrapping_add(DT), keep_first: keep, class, class_pct, groups: Vec::new(), status,
    };
    count_group(c, &mut ch, t)?;
    chains.push(ch);
    c.set_i32(combat, COUNT, chains.len() as i32, "no +0x490 chains word at chain allocation")?;
    Ok(chains.len() - 1)
}

fn group_of(c: &mut impl ChainCalls, v: Ptr) -> R<i32> {
    c.i32(v, 0x1f0, "char+0x1f0 pierce group")
}

fn count_group(c: &mut impl ChainCalls, ch: &mut Chain, v: Ptr) -> R<()> {
    if c.get_type(v)? != 1 || pierce_group_limit(c, v)? < 1 {
        return Ok(());
    }
    let g = group_of(c, v)?;
    match ch.groups.iter_mut().find(|e| e.0 == g) {
        Some(e) => e.1 += 1,
        None => ch.groups.push((g, 1)),
    }
    Ok(())
}

/// The hop damage × (100 − reduction) / 100; true when the chain ends (a damaging chain reached 0, a healing one
/// turned positive).
fn reduce(ch: &mut Chain) -> bool {
    let raw = (100 - ch.reduction).wrapping_mul(ch.damage);
    ch.damage = raw / 100;
    if raw < 100 { ch.damage0 > 0 } else { ch.damage0 < 0 }
}

fn step(c: &mut impl ChainCalls, combat: Ptr, ch: &mut Chain, dt: i32) -> R<()> {
    if ch.hits.is_empty() {
        return Ok(());
    }
    let old = ch.countdown;
    ch.countdown = old.wrapping_sub(dt);
    if ch.countdown != 0 && old >= dt {
        return Ok(());
    }
    let mut any;
    loop {
        if !ch.keep_first && reduce(ch) {
            *ch = Chain::default();
            return Ok(());
        }
        let n = ch.hits.len() as i32;
        any = false;
        while ch.frontier < n {
            let from = ch.hits[ch.frontier as usize];
            ch.frontier += 1;
            if from == 0 || barrier_radius(c, from)? >= 1 || ch.factor < 1 {
                continue;
            }
            let mut v = hop_pick(c, combat, from, ch)?;
            let mut j = 0;
            while v != 0 {
                any = true;
                hop(c, combat, ch, v)?;
                ch.hits.push(v);
                j += 1;
                if j >= ch.factor {
                    break;
                }
                v = hop_pick(c, combat, from, ch)?;
            }
        }
        if ch.keep_first && reduce(ch) {
            *ch = Chain::default();
            return Ok(());
        }
        let d = ch.depth;
        ch.depth = d.wrapping_sub(1);
        if d < 3 {
            *ch = Chain::default();
            return Ok(());
        }
        let old = ch.countdown;
        ch.countdown = old.wrapping_add(ch.delay);
        if old as i64 + ch.delay as i64 > 0 {
            break;
        }
    }
    if !any {
        *ch = Chain::default();
    }
    Ok(())
}

/// One victim of a hop: the hit (skipped at its pierce group's limit), then its group count.
fn hop(c: &mut impl ChainCalls, combat: Ptr, ch: &mut Chain, v: Ptr) -> R<()> {
    let char = c.get_type(v)? == 1;
    if ch.damage0 >= 1 && char {
        let limit = pierce_group_limit(c, v)?;
        if limit >= 1 {
            let g = group_of(c, v)?;
            if limit <= ch.groups.iter().find(|e| e.0 == g).map_or(0, |e| e.1) {
                return Ok(());
            }
        }
    }
    let mut d = ch.damage;
    if !ch.keep_first {
        if prefer_helper(c, ch.class, v)? {
            d = ch.class_pct.wrapping_mul(d) / 100;
        }
        if d < 0 && is_hero(c, v)? {
            let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
            let mods = modifier_lookup(c, owner)?;
            if mods != 0 && immunity_check(c, mods, 0x6e)? {
                return missing("unsupported hero heal percent (property=0x6e)");
            }
            let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
            d = c.i32(data, 0x240, "data+0x240 hero percent")?.wrapping_mul(d) / 100;
        }
    }
    let hp = hitpoint_getter(c, v)?;
    if hp == 0 {
        return missing("chain hop victim without a hitpoint component");
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let gid = c.i32(owner, 0x30, "obj+0x30 gid")?;
    c.hop_hit(hp, d, gid, owner)?;
    if let Some((stun, slow, pct)) = ch.status {
        hit_status(c, v, stun, slow, pct)?;
    }
    count_group(c, ch, v)
}
