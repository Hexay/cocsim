//! Memory and record handling for one combat tick: reads over the pass image, a write log and the answers to target
//! searches.
use super::env_hit::SHADOW;
use super::env_slow::SlowAdd;
use crate::image::Image;
use crate::layout::{Placed, View};
use crate::hit_spell::HitCast;
use crate::mem::{ADDR_MASK, Mem, Ptr, R};
use crate::memory::{Memory, ability_ptrs};
use crate::walk_map::price_now;
use crate::writes::Cover;
use crate::fast_hash::FastMap as HashMap;

pub struct BattleEnv<'a> {
    pub m: Memory<'a>,
    /// callees answered from a record or assumed, with the reason
    pub fallbacks: Vec<String>,
    /// The state at t, where hitpoints start from.
    pub hp_t: Option<&'a Image>,
    /// The state at t + 1.
    pub t1: Option<&'a Image>,
    /// Tile map for the A* search, built on first use.
    pub astar_map: Option<std::sync::Arc<crate::tile_map::TileMap>>,
    /// `Image::roster`, looked up on first use
    pub(super) roster: Option<Option<std::sync::Arc<crate::data_names::Roster>>>,
    /// Target candidate lists, carried across samples.
    pub cand_lists: HashMap<Ptr, Vec<Ptr>>,
    /// The chain objects of combat +0x480, carried the same way (env_chain.rs)
    pub chains: HashMap<Ptr, Vec<crate::chain::Chain>>,
    /// Teams of freed objects, used to drop them from untracked candidate lists.
    pub freed_teams: Option<HashMap<Ptr, i32>>,
    /// Paths and wall lists laid by the simulation, for later sub-steps.
    pub laid: Vec<super::env_move::Laid>,
    pub move_rngs: Vec<(Ptr, u32)>,
    /// Whether new projectiles are collected for the driver to add.
    pub births: bool,
    /// Only the Phoenix hatch's projectile is born, and status lists are read as already ticked.
    pub hatch_births: bool,
    pub born: Vec<Vec<u8>>,
    pub slows: Vec<SlowAdd>,
    /// Hit spells cast by arriving projectiles, or None to not cast them.
    pub hit_casts: Option<Vec<HitCast>>,
    /// per queued cast, how many `spawns` came before it (stage.rs `by_cast`)
    pub(super) cast_after: Vec<usize>,
    /// per queued cast, how many `kills` came before it (kill_order.rs `Deaths`)
    pub(super) cast_kills: Vec<usize>,
    pub summons: Vec<crate::spell_summon::Summon>,
    pub recalls: Vec<super::recall::RecallOp>,
    /// Summoned children of characters, as (parent, child).
    pub spawns: Vec<(Ptr, crate::check_spawning::Kid)>,
    /// The characters that died, in the order they did (death.rs `in_kill_order`)
    pub kills: Vec<Ptr>,
    /// A Crafting Station's ability setup (station.rs): the abilities whose activation made its extras
    pub season: Option<Vec<Ptr>>,
    /// Abilities granted by activations, or None to stop at a grant.
    pub grants: Option<Vec<crate::ability_grant::Grant>>,
    /// Bunker slot lists rewritten by a shot's Clan Castle share (the last per bunker wins), or None to stop at a
    /// share.
    pub cc_slots: Option<Vec<(Ptr, Vec<crate::bunker::Slot>)>>,
    /// The 2a character pass runs: gathers scan the character list (grid.rs)
    pub grid_stale: bool,
    /// Characters that evolved during their object tick.
    pub evolves: Vec<Ptr>,
    /// Set when the caller handles `recalls`, so recall list events may be queued.
    pub recall_lists: bool,
    /// Set for the movement pass, which births nothing.
    pub free_run: bool,
    /// The projectile whose arrival tail is left (0 none; stage.rs `shot_tail`); None: nobody runs tails
    pub tail: Option<Ptr>,
    /// 3b, 3c: the image's level +0x60 already counts this frame (clocks.rs `rest`), the client's does not yet
    pub frame_counted: bool,
    /// The writes land on the very image they were read over: one that changes nothing is dropped.
    pub lands_here: bool,
}

impl<'a> BattleEnv<'a> {
    pub fn new(m: Memory<'a>) -> Self {
        BattleEnv { m, fallbacks: Vec::new(), hp_t: None, t1: None,
                  astar_map: None, roster: None,cand_lists: HashMap::default(), chains: HashMap::default(),freed_teams: None, laid: Vec::new(), move_rngs: Vec::new(), births: false, hatch_births: false,
                  born: Vec::new(), slows: Vec::new(), hit_casts: None, cast_after: Vec::new(), cast_kills: Vec::new(), summons: Vec::new(), recalls: Vec::new(), spawns: Vec::new(), kills: Vec::new(), season: None,
                  grants: None, cc_slots: None, grid_stale: false, evolves: Vec::new(),
                  recall_lists: false, free_run: false, tail: None, frame_counted: false, lands_here: false }
    }

    /// Runs `f`; on `Err` its writes are rolled back.
    pub(super) fn attempt<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let mark = self.m.writes.begin();
        let (laid, rngs, born, slows) = (self.laid.len(), self.move_rngs.len(), self.born.len(), self.slows.len());
        let (casts, after, at) = (self.hit_casts.as_ref().map_or(0, Vec::len), self.cast_after.len(), self.cast_kills.len());
        let (summons, spawns, recalls) = (self.summons.len(), self.spawns.len(), self.recalls.len());
        let (grants, kills) = (self.grants.as_ref().map_or(0, Vec::len), self.kills.len());
        let cc = self.cc_slots.as_ref().map_or(0, Vec::len);
        let r = f(self);
        if r.is_ok() {
            self.m.writes.commit(mark);
        } else {
            self.m.writes.rollback(mark);
            self.laid.truncate(laid);
            self.move_rngs.truncate(rngs);
            self.born.truncate(born);
            self.slows.truncate(slows);
            self.hit_casts.iter_mut().for_each(|v| v.truncate(casts));
            self.cast_after.truncate(after);
            self.cast_kills.truncate(at);
            self.summons.truncate(summons);
            self.spawns.truncate(spawns);
            self.kills.truncate(kills);
            self.recalls.truncate(recalls);
            self.grants.iter_mut().for_each(|v| v.truncate(grants));
            self.cc_slots.iter_mut().for_each(|v| v.truncate(cc));
        }
        r
    }
}

impl BattleEnv<'_> {
    /// A hit word an earlier hit of this pass wrote (SHADOW, env_hit.rs) reads as written: the client's later ticks
    /// see the kill at once (hp_0_test of another combat's target).
    #[inline(never)]
    fn read_on(&mut self, a: Ptr, n: usize, w: &str) -> R<u64> {
        if a & SHADOW == 0 && self.m.writes.near_high(a) {
            if let Cover::All(v) = self.m.writes.cover(a | SHADOW, n) {
                return Ok(v);
            }
        }
        self.m.read_on(a, n, w)
    }
}

impl Mem for BattleEnv<'_> {
    #[inline(always)]
    fn view<'s, V: View<'s>>(&'s self, a: Ptr) -> Option<V> {
        self.m.clean_in(a, V::SIZE, V::LINES).and_then(V::of)
    }
    #[inline(always)]
    fn placed(&self, o: Ptr) -> Option<Placed> { self.m.placed(o) }
    #[inline(always)]
    fn read(&mut self, a: Ptr, n: usize, w: &str) -> R<u64> {
        match self.m.quick(a, n) {
            Some(v) => Ok(v),
            None => self.read_on(a, n, w),
        }
    }
    #[inline]
    fn component(&mut self, obj: Ptr, off: u64, bits: u64, mask: u8, w: &str) -> R<Ptr> {
        if let Some(o) = self.m.clean(obj, off.max(bits) + 8) {
            let v = u64::from_le_bytes(o[off as usize..off as usize + 8].try_into().unwrap());
            // a data pointer the image does not hold needs the full read
            if v >> 48 & 0xff != 0xff {
                let p = v & ADDR_MASK;
                return Ok(if o[bits as usize] & mask == 0 { 0 } else { p });
            }
        }
        let p = self.ptr(obj, off, w)?;
        Ok(if p == 0 || self.u8(obj, bits, "obj component bits")? & mask == 0 { 0 } else { p })
    }
    fn active_property(&mut self, comp: Ptr, prop: i32) -> R<bool> {
        let img = self.m.img;
        let Some(o) = img.ability_list(comp) else {
            return self.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")?.into_iter()
                .try_fold(false, |any, a| Ok(any || self.ability_has(a, prop)?));
        };
        if !self.m.may_have(comp, o, prop) {
            return Ok(false);
        }
        for a in ability_ptrs(o) {
            if self.ability_has(a, prop)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    // a projectile freed this sample (its last step, sub.rs ghost) keeps its type at t
    fn get_type(&mut self, o: Ptr) -> R<i32> {
        self.m.get_type(o).or_else(|e| match self.hp_t.and_then(|t| t.objs.get(&o)).map(|x| x.pool) {
            Some(1) => Ok(2),
            _ => Err(e),
        })
    }
    fn global_u8(&mut self, off: u64) -> R<u8> { self.m.global_u8(off) }
    fn global_i32(&mut self, off: u64) -> R<i32> { self.m.global_i32(off) }
    fn def_word(&mut self, d: Ptr, off: u64, w: &str) -> R<i64> { self.m.def_word(d, off, w) }
    fn level_word(&mut self, d: Ptr, off: u64, l: i32, w: &str) -> R<i64> { self.m.level_word(d, off, l, w) }
    fn write(&mut self, a: Ptr, n: usize, v: u64, w: &str) -> R<()> {
        if self.lands_here && self.m.quick(a, n) == Some(v) {
            return Ok(());
        }
        self.m.write(a, n, v, w)
    }
    fn ptr_list(&mut self, b: Ptr, d: u64, c: u64, w: &str) -> R<Vec<Ptr>> { self.m.ptr_list(b, d, c, w) }
    fn forget_paths(&mut self) { self.m.img.paths.borrow_mut().clear() }
    fn reprice_wall(&mut self, b: Ptr) -> R<()> {
        let cost = price_now(self, b)?;
        self.m.img.repriced.borrow_mut().insert(b, cost);
        self.astar_map = None;
        Ok(())
    }
}
