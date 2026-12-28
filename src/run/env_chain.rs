//! Chain attacks, the hops that jump from one target to the next. A failed hop or chain creation is skipped on its own
//! without stopping the rest.
use super::env::BattleEnv;
use crate::chain::{Chain, ChainCalls, chain_hit, hops};
use crate::find_target::smart_healer_gate;
use crate::hit::hit;
use crate::mem::{Mem, Ptr, R, missing};

impl ChainCalls for BattleEnv<'_> {
    fn hop_candidates(&mut self, combat: Ptr) -> R<Vec<Ptr>> {
        let same = smart_healer_gate(self, combat)?;
        let v = self.live_team(combat, same)?;
        self.cand_lists.insert(combat, v.clone());
        self.set_i32(combat, 0x22c, v.len() as i32, "no +0x22c smart healer candidates")?;
        Ok(v)
    }
    fn take_chains(&mut self, combat: Ptr) -> R<Vec<Chain>> {
        let n = self.i32(combat, 0x490, "combat+0x490 chains")?;
        match self.chains.remove(&combat) {
            Some(v) if v.len() as i32 == n => Ok(v),
            None if n == 0 => Ok(Vec::new()),
            _ => missing("combat+0x480 chains (not recorded, untracked)"),
        }
    }
    fn put_chains(&mut self, combat: Ptr, chains: Vec<Chain>) {
        if !chains.is_empty() {
            self.chains.insert(combat, chains);
        }
    }
    fn hop_hit(&mut self, hp: Ptr, dmg: i32, src_gid: i32, src: Ptr) -> R<()> {
        if let Err(m) = self.attempt(|e| hit(e, hp, dmg, src_gid, src)) {
            self.fallbacks.push(format!("chain hop hit skipped: {}", m.0));
        }
        Ok(())
    }
}

impl BattleEnv<'_> {
    pub(super) fn chain_hops(&mut self, combat: Ptr) -> R<()> {
        self.attempt(|e| hops(e, combat))
    }

    pub(super) fn chain_strike(&mut self, combat: Ptr, t: Ptr) -> R<()> {
        let before = self.chains.get(&combat).cloned();
        if let Err(m) = self.attempt(|e| chain_hit(e, combat, t)) {
            self.restore_chains(combat, before);
            self.fallbacks.push(format!("zone chain skipped: {}", m.0));
        }
        Ok(())
    }

    pub(super) fn restore_chains(&mut self, combat: Ptr, before: Option<Vec<Chain>>) {
        match before {
            Some(v) => self.chains.insert(combat, v),
            None => self.chains.remove(&combat),
        };
    }

    pub(super) fn chains_forget(&mut self, combat: Ptr, obj: Ptr) -> R<()> {
        let mut v = self.take_chains(combat)?;
        v.iter_mut().flat_map(|ch| ch.hits.iter_mut()).filter(|h| **h == obj).for_each(|h| *h = 0);
        self.put_chains(combat, v);
        Ok(())
    }
}
