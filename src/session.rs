//! A battle played interactively: act, step, observe and fork, on the same simulation as `Tables::run`.
use crate::api::Tables;
use crate::run::act::Refused;
use crate::run::battle::Battle;
use crate::run::battle_army::{DEPLOY, HERO, SPELL};
use crate::run::birth::PlaceCmd;
pub use crate::run::observe::FIELDS;
use crate::run::state_hash::StateHash;
use serde_json::{Value, json};

/// What the attacker does. Positions are in 1/512 tile; `castle`: from the attacker's Clan Castle.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Deploy { unit: u32, x: i32, y: i32, castle: bool },
    Spell { spell: u32, x: i32, y: i32, castle: bool },
    Hero { hero: u32, x: i32, y: i32 },
    Ability { data: u32 },
    /// Places the units of a recall list again; `castle`: of a Clan Castle's Recall.
    Redeploy { list: u32, x: i32, y: i32, castle: bool },
    Surrender,
}

impl Action {
    /// `kind`: deploy, spell, hero, ability, redeploy or surrender.
    pub fn named(kind: &str, data: u32, x: i32, y: i32, castle: bool) -> Result<Action, String> {
        Ok(match kind {
            "deploy" => Action::Deploy { unit: data, x, y, castle },
            "spell" => Action::Spell { spell: data, x, y, castle },
            "hero" => Action::Hero { hero: data, x, y },
            "ability" => Action::Ability { data },
            "redeploy" => Action::Redeploy { list: data, x, y, castle },
            "surrender" => Action::Surrender,
            _ => return Err(format!("no action {kind}")),
        })
    }
}

/// A fork (`clone`) plays on independently, on any thread.
#[derive(Clone)]
pub struct Session {
    battle: Battle,
    hash: Option<StateHash>,
    /// (command type, GlobalID, level) of everything the army can place
    levels: Vec<(i32, u32, i32)>,
}

// Forks share memory with the battle they came from and may play on other threads, so its counts must be atomic (Arc).
const _: () = {
    const fn on_any_thread<T: Send>() {}
    on_any_thread::<Session>()
};

impl Session {
    /// `input` as `Tables::run` takes it, with "levels" for the actions. Its own commands run at their sub-steps.
    pub fn new(tables: &Tables, input: &Value, digest: bool) -> Result<Session, String> {
        let (battle, setup) = tables.start(input)?;
        if !setup.is_empty() {
            return Err(setup.into_keys().collect::<Vec<_>>().join("; "));
        }
        let levels = input["levels"].as_array().into_iter().flatten()
            .filter_map(|r| Some((r[0].as_i64()? as i32, r[1].as_u64()? as u32, r[2].as_i64()? as i32))).collect();
        Ok(Session { battle, hash: digest.then(StateHash::default), levels })
    }

    pub fn act(&mut self, action: Action) -> Result<(), Refused> {
        let (ct, data, x, y) = match action {
            Action::Deploy { unit, x, y, castle } => (if castle { -DEPLOY } else { DEPLOY }, unit, x, y),
            Action::Spell { spell, x, y, castle } => (if castle { -SPELL } else { SPELL }, spell, x, y),
            Action::Hero { hero, x, y } => (HERO, hero, x, y),
            Action::Ability { data } => return self.battle.ability(data),
            Action::Redeploy { list, x, y, castle } => return self.battle.redeploy(list, castle, x, y),
            Action::Surrender => return self.battle.surrender(),
        };
        let level = self.levels.iter().find(|l| (l.0, l.1) == (ct, data)).ok_or("army")?.2;
        self.battle.place(PlaceCmd { sub: 0, ct, data, x, y, level })
    }

    /// Plays up to `n` sub-steps and returns how many; the battle's end stops it. Work the simulator had to leave out
    /// is an error.
    pub fn step(&mut self, n: u32) -> Result<u32, String> {
        let from = self.battle.now();
        while self.battle.now() - from < n && self.battle.ended().is_none() {
            if !self.battle.step() {
                break;
            }
            if let Some(h) = &mut self.hash {
                h.step(self.battle.now(), self.battle.image());
            }
        }
        match self.battle.failure() {
            Some(why) => Err(why),
            None => Ok(self.battle.now() - from),
        }
    }

    pub fn observe(&self, reveal_all: bool) -> Value {
        self.battle.observe(reveal_all)
    }

    pub fn shots(&self) -> Value {
        self.battle.shots()
    }

    /// As `Tables::run` returns it for the battle so far.
    pub fn summary(&self) -> Value {
        let mut out = self.battle.summary();
        out["setup"] = json!({});
        if let Some(h) = &self.hash {
            out["digest"] = json!(h.clone().finish(self.battle.now()));
        }
        out
    }
}
