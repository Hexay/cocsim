//! Commands given to a running battle. Each is checked as the game would check it, then queued for the next sub-step.
use super::battle::Battle;
use super::battle_army::{DEPLOY, HERO as HERO_DEPLOY, SPELL, refusal};
use super::battle_log::{LogCmd, LogKind};
use super::birth::PlaceCmd;
use super::cmd::{AbilityCmd, HERO, attackers};
use super::env::BattleEnv;
use crate::geom::MAP_TILES;
use crate::hero_ability::hero_ability_command;
use crate::memory::Memory;

/// Why a command was refused: a reason of `refuse` (battle_army.rs), "ability" (no live hero or unit that can use one
/// now) or "over" (the battle has ended).
pub type Refused = &'static str;

impl Battle {
    /// Places a troop, spell or hero; `c.sub` is set here.
    pub fn place(&mut self, c: PlaceCmd) -> Result<(), Refused> {
        let c = PlaceCmd { sub: self.next()?, ..c };
        let on_map = 0..MAP_TILES << 9;
        if !on_map.contains(&c.x) || !on_map.contains(&c.y) {
            return Err("tile");
        }
        let mut army = self.army.clone();
        for queued in self.cmds.places.iter().filter(|q| q.sub == c.sub) {
            army.deploy(&self.overlay, queued);
        }
        let why = self.recorded(|b| refusal(&mut b.img, &b.overlay, &b.cmds, &mut army, &c, &mut b.tally));
        if let Some(why) = why {
            return Err(why);
        }
        self.cmds.places.push(c);
        self.log(&c);
        Ok(())
    }

    /// The battle log's command of a placement; the log lists a sub-step's by kind, then id.
    fn log(&mut self, c: &PlaceCmd) {
        let (kind, lvl) = match c.ct {
            HERO_DEPLOY => (LogKind::Hero, 0),
            SPELL => (LogKind::Spell, c.level - 1),
            DEPLOY => (LogKind::Deploy, c.level - 1),
            ct if ct == -SPELL => (LogKind::CcSpell, c.level - 1),
            _ => (LogKind::CcTroop, 0),
        };
        self.cmds.log.push(LogCmd { sub: c.sub, kind, data: c.data, lvl });
        self.cmds.log.sort_by_key(|l| (l.sub, l.kind as u8, l.data, l.lvl));
    }

    /// Uses the ability of hero `data`, or of every unit `data`.
    pub fn ability(&mut self, data: u32) -> Result<(), Refused> {
        let sub = self.next()?;
        if !self.ability_ready(data) {
            return Err("ability");
        }
        self.cmds.abilities.push(AbilityCmd { sub, hero: data });
        // heroes' commands run before units', as in a replay's list
        self.cmds.abilities.sort_by_key(|a| (a.sub, a.hero / 1_000_000 != HERO));
        Ok(())
    }

    pub fn surrender(&mut self) -> Result<(), Refused> {
        let sub = self.next()?;
        self.cmds.surrender = Some(self.cmds.surrender.map_or(sub, |s| s.min(sub)));
        Ok(())
    }

    fn next(&self) -> Result<u32, Refused> {
        if self.ended().is_some() { Err("over") } else { Ok(self.now() + 1) }
    }

    /// Whether the ability command would run now: a trial whose writes are dropped.
    pub fn ability_ready(&self, data: u32) -> bool {
        let on = attackers(&self.img, data);
        if data / 1_000_000 != HERO {
            return !on.is_empty();
        }
        on.first().is_some_and(|e| {
            let mut env = BattleEnv::new(Memory::new(&self.img, &self.overlay, None));
            env.hp_t = Some(&self.img);
            (env.births, env.recall_lists) = (true, true);
            (env.hit_casts, env.grants) = (Some(Vec::new()), Some(Vec::new()));
            env.attempt(|c| hero_ability_command(c, e.owner)).is_ok_and(|what| what == "ran")
        })
    }
}
