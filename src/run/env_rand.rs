//! Random draws and path pricing for a combat. A recorded answer is used first, otherwise the value is computed.
use super::env::BattleEnv;
use crate::choose::ChooseCalls;
use crate::gather_key::KeyCalls;
use crate::goal::goal;
use crate::goal_ground::ground_goal;
use crate::price::PriceCalls;
use crate::range::reach;
use crate::mem::{Mem, Ptr, R};

impl KeyCalls for BattleEnv<'_> {
    fn rand(&mut self, state: Ptr, n: i32) -> R<i32> {
        let mut s = self.read(state, 4, "LogicRandom state")? as u32;
        let v = crate::idle_walk::logic_rand(&mut s, n);
        if n >= 1 {
            self.write(state, 4, s as u64, "no LogicRandom state")?;
        }
        Ok(v)
    }
    fn anchor_pos(&mut self, mov: Ptr, anchor: Ptr) -> R<(i32, i32)> {
        crate::home_walk::HomeCalls::follow_centre(self, mov, anchor)
    }
}

impl ChooseCalls for BattleEnv<'_> {
    fn price(&mut self, mov: Ptr, cand: Ptr) -> R<i32> {
        Ok(crate::price::price(self, mov, cand)?.price)
    }
}

impl PriceCalls for BattleEnv<'_> {
    /// The goal of a priced path: the point from which the candidate is within reach.
    fn plan_goal(&mut self, mov: Ptr, cand: Ptr) -> R<Option<(i32, i32)>> {
        let r = reach(self, mov, cand)?;
        let found = match goal(self, mov, cand, r)? {
            Some(f) => f,
            None => ground_goal(self, mov, cand, r)?,
        };
        Ok(found.then_some((self.i32(mov, 0x138, "mov+0x138 goal")?, self.i32(mov, 0x13c, "mov+0x13c goal")?)))
    }
}
