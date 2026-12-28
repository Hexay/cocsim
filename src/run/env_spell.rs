//! Spells cast by projectiles when they hit. A cast is queued and the spell is built afterwards.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_slow::apply_slows;
use super::env_shot::{add_births, add_head};
use super::alloc::{Ask, BirthAlloc};
use super::birth::{SPELL, def_gid, stage};
use super::grant::build_grants;
use super::recall::{RecallOp, hand_over};
use super::spawn::{BornIn, build_spawns};
use super::summon::build_summons;
use super::sub::SubOut;
use super::tally::Tally;
use crate::ability_grant::Grant;
use crate::ability_spell::first_tick;
use crate::check_spawning::Kid;
use crate::spell_tick::spell_tick;
use crate::image::{Image, Obj};
use crate::hit_spell::{After, HitCast, HitSpellCalls, build};
use crate::memory::Memory;
use crate::mem::{Mem, Ptr, R, missing};
use crate::spell_summon::Summon;
use crate::memory::Overlay;
use crate::stage_lay::with_stage_laid;
use crate::shot::ShotCalls;

const OBJ_MGR: u8 = 33;
const SPELL_LEN: usize = 0x200;
const ABILITY_POISON_SPELL: u64 = 0x10808;

impl HitSpellCalls for BattleEnv<'_> {
    fn data_gid(&mut self, data: Ptr) -> u32 {
        def_gid(self.m.img, data).unwrap_or(0)
    }

    fn attacker_town_hall(&mut self) -> R<(i32, i32)> {
        self.m.overlay.attacker_town_hall.map_or_else(|| missing("no attacker Town Hall"), Ok)
    }

    fn spell_data(&mut self, gid: u32) -> Ptr {
        self.pdata_ptr(gid)
    }

    fn leave_tail(&mut self, p: Ptr) -> bool {
        self.tail.as_mut().map(|t| *t = p).is_some()
    }

    fn poison_spell_gid(&mut self, ab: Ptr) -> R<u32> {
        let sad = self.ptr(ab, 0x10, "ability+0x10 SpecialAbilityData")?;
        let level = self.i32(ab, 0x58, "ability+0x58 level")?.max(0) as usize;
        Ok(self.m.data_level(sad, ABILITY_POISON_SPELL, level, "ability data+0xa8 PoisonOnHitSpell")? as u32)
    }

    fn spell_column(&mut self, gid: u32, off: u64, level: i32, what: &str) -> R<i32> {
        match self.m.overlay.data.get(&gid).and_then(|r| r.get(&off)).filter(|v| !v.is_empty()) {
            Some(v) => Ok(v[(level.max(0) as usize).min(v.len() - 1)] as i32),
            None => missing(format!("{what} (no overlay column for SpellData {gid})")),
        }
    }

    fn cast_hit_spell(&mut self, cast: HitCast) -> R<()> {
        if let Some(v) = self.hit_casts.as_mut() {
            v.push(cast);
            self.cast_after.push(self.spawns.len());
            self.cast_kills.push(self.kills.len());
        }
        Ok(())
    }

    fn aura_pending(&mut self, ab: Ptr) -> bool {
        self.hit_casts.as_ref().is_some_and(|v| v.iter().any(|h| matches!(h.after, After::AuraSlot(a) | After::AuraSlotStep(a) if a == ab)))
    }

    fn targeted_projectile(&mut self, spell: Ptr, target: Ptr) -> R<()> {
        crate::spell_target::projectile(self, spell, target)
    }

    fn throw_debris(&mut self, spell: Ptr, damage: i32, radius: i32) -> R<()> {
        crate::spell_debris::throw_debris(self, spell, damage, radius)
    }

    /// Troop summons are queued when the simulator creates units itself. Otherwise the tick stops here.
    fn summon_troops(&mut self, pulse: Summon) -> R<()> {
        if self.hit_casts.is_none() {
            return missing("unsupported spell SummonTroop");
        }
        self.summons.push(pulse);
        Ok(())
    }

    fn recall_held(&mut self, spell: Ptr, held: Vec<Ptr>) {
        if self.hit_casts.is_some() {
            self.recalls.push(RecallOp::Spell(spell, None, held));
        }
    }

    fn recall_handed(&mut self, spell: Ptr) {
        let a = self.u8(spell, 0x164, "spell+0x164 recall side").unwrap_or(0);
        let pending = self.recalls.iter_mut().rev().find_map(|r| match r {
            RecallOp::Spell(s, side @ None, _) if *s == spell => Some(side),
            _ => None,
        });
        if let Some(side) = pending {
            *side = Some(a);
        }
    }

    fn recall_ability(&mut self, ab: Ptr, held: Vec<Ptr>) -> R<()> {
        if !self.recall_lists {
            return missing("unsupported recall ability list");
        }
        self.recalls.push(RecallOp::Ability(ab, held));
        Ok(())
    }

    fn recall_close(&mut self, ab: Ptr, owner: Ptr, back: Vec<Ptr>) -> R<()> {
        if !self.recall_lists {
            return missing("unsupported recall ability list close");
        }
        self.recalls.push(RecallOp::Close(ab, owner, back));
        Ok(())
    }
}

impl BattleEnv<'_> {
    /// Spells cast during the spell tick are reached in the same sub-step, because they join the list being walked.
    pub(super) fn casts_reach_2b(&mut self) {
        for h in self.hit_casts.iter_mut().flatten() {
            h.after = h.after.reach_2b();
        }
    }
}

/// Builds the sub-step's queued casts into `img`; built addresses join `made` and are returned.
pub fn build_casts(img: &mut Image, casts: Vec<HitCast>, al: &dyn BirthAlloc, overlay: &Overlay,
                   tally: &mut Tally) -> Vec<Ptr> {
    build_into(img, None, casts, al, overlay, tally)
}

/// The sub-step's writes not landed yet, and the image at its start.
pub(super) type StageOut<'a> = (&'a Image, &'a mut SubOut);

/// Builds the stage's queued spells on a logic sub-step before its pass. A spell's first tick can kill, so its writes
/// carry into later stages.
pub(super) fn build_into(img: &mut Image, out: Option<StageOut>, casts: Vec<HitCast>, al: &dyn BirthAlloc,
                         overlay: &Overlay, tally: &mut Tally) -> Vec<Ptr> {
    build_killing(img, out, casts, al, overlay, tally, &mut Vec::new())
}

/// `build_into`; without `out`, the characters the first ticks killed join `kills`.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_killing(img: &mut Image, mut out: Option<StageOut>, casts: Vec<HitCast>, al: &dyn BirthAlloc, overlay: &Overlay,
                            tally: &mut Tally, kills: &mut Vec<Ptr>) -> Vec<Ptr> {
    let mut born = Vec::new();
    for h in casts {
        // A very short-lived spell may never have had its data object loaded.
        add_head(img, h.data);
        let Some(gid) = def_gid(img, h.data) else {
            tally.tick(&format!("hit spell: no data head {:#x} ({:?})", h.data, h.after));
            continue;
        };
        let Some(mgr) = img.objs.iter().find(|(_, o)| o.pool == OBJ_MGR).map(|(a, _)| *a) else { continue };
        let Some(b) = al.object(img, overlay, Ask { pool: SPELL, data: gid }) else { continue };
        let mut fr = img.clone();
        let len = al.len(SPELL);
        fr.objs.insert(b.ch, Obj { pool: SPELL, bytes: vec![0; len] });
        fr.objs.insert(b.heap10, Obj { pool: 255, bytes: vec![0; 8] });
        let built = stage(&mut fr, overlay, |c| build(c, &b, &h, mgr));
        fr.objs.remove(&b.heap10);
        let what = match h.after {
            After::Nothing => "hit spell",
            After::Step => "chain spell",
            After::TroopAura(_) => "troop aura spell",
            _ => "ability spell",
        };
        match built.and_then(|()| after(&mut fr, lend(&mut out), overlay, b.ch, h.after)) {
            Ok(then) => {
                tally.tick(&format!("{what}: built"));
                *img = fr;
                born.push(b.ch);
                kills.extend(then.kills);
                let chained = then.casts.into_iter().map(|c| HitCast { after: c.after.cast_by(h.after), ..c }).collect();
                born.extend(build_killing(img, lend(&mut out), chained, al, overlay, tally, kills));
                born.extend(match &mut out {
                    Some((_, o)) => with_stage_laid(img, &mut o.writes, SHADOW,
                                                    |img| build_summons(img, then.summons, al, overlay, tally)),
                    None => build_summons(img, then.summons, al, overlay, tally),
                });
                born.extend(build_grants(img, then.grants, al, overlay, tally));
                let release = |img: &mut Image, tally: &mut Tally| {
                    build_spawns(img, then.releases, BornIn::Stage, overlay, al, &overlay.troops, tally)
                };
                born.extend(match &mut out {
                    Some((_, o)) => with_stage_laid(img, &mut o.writes, SHADOW, |img| release(img, tally)),
                    None => release(img, tally),
                });
            }
            Err(e) => tally.tick(&format!("{what}: {}", e.0)),
        }
    }
    born
}

fn lend<'b>(out: &'b mut Option<StageOut>) -> Option<StageOut<'b>> {
    out.as_mut().map(|(t, o)| (*t, &mut **o))
}

/// What a built spell's own first tick made, still to build.
#[derive(Default)]
struct Then {
    casts: Vec<HitCast>,
    summons: Vec<Summon>,
    grants: Vec<Grant>,
    releases: Vec<(Ptr, Kid)>,
    kills: Vec<Ptr>,
}

/// The cast's follow-up on the built spell `sp` (hit_spell.rs `After`). Without `out` the writes land in `img`, hit
/// words without their SHADOW bit; with it they join the stage's, and only the new objects' land.
fn after(img: &mut Image, out: Option<StageOut>, overlay: &Overlay, sp: Ptr, then: After) -> R<Then> {
    let own = |a: u64| (sp..sp + SPELL_LEN as u64).contains(&a);
    let (writes, slows, born, recalls, mut made) = {
        let mut env = BattleEnv::new(Memory::new(img, overlay, None));
        env.hp_t = Some(img);
        if let Some((t, o)) = &out {
            env.hp_t = Some(t);
            // a reused slot: the stage's words there are the freed spell's
            env.m.writes = o.writes.iter().filter(|(a, _)| !own(*a)).collect();
        }
        (env.births, env.hit_casts, env.grants, env.recall_lists) = (true, Some(Vec::new()), Some(Vec::new()), true);
        match then {
            After::Nothing => {}
            After::Tick => env.attempt(|c| first_tick(c, sp))?,
            After::TickStep => env.attempt(|c| first_tick(c, sp).and_then(|()| spell_tick(c, sp)))?,
            After::Step => env.attempt(|c| spell_tick(c, sp))?,
            After::AuraSlot(ab) => env.write(ab + 0x28, 8, sp, "ability+0x28 aura spell")?,
            After::AuraSlotStep(ab) => {
                env.write(ab + 0x28, 8, sp, "ability+0x28 aura spell")?;
                env.attempt(|c| spell_tick(c, sp))?
            }
            After::TroopAura(ch) => env.write(ch + 0x1b0, 8, sp, "char+0x1b0 aura")?,
        }
        (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.slows), std::mem::take(&mut env.born),
         std::mem::take(&mut env.recalls),
         Then { casts: env.hit_casts.take().unwrap_or_default(), summons: std::mem::take(&mut env.summons),
                grants: env.grants.take().unwrap_or_default(), releases: std::mem::take(&mut env.spawns), kills: std::mem::take(&mut env.kills) })
    };
    if let Some((t, o)) = out {
        for (a, b) in writes.iter().filter(|(a, _)| *a & SHADOW == 0 && (own(*a) || t.holding(*a).is_none())) {
            img.poke(a, b);
        }
        o.writes = writes;
        o.slows.extend(slows);
        o.born.extend(born);
        o.recalls.extend(recalls);
        o.kills.append(&mut made.kills);
        return Ok(made);
    }
    for (a, b) in writes {
        img.poke(a & !SHADOW, b);
    }
    add_births(img, born);
    hand_over(img, recalls);
    apply_slows(img, slows);
    Ok(made)
}
