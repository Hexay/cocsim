//! Casts a projectile's hit spell where it lands.
use super::char_ctor::{Born, w8, w32, w64};
use super::fire_aim::set_length;
use super::mem::{Mem, Ptr, R};
use super::mover::atan2deg;
use super::spell_place::{Cast, add_spell, spell_ctor};
use super::vt::{x, y};

/// A spell word the cast sets after the ctor: (offset, bytes, value).
pub type Word = (u64, usize, u64);

#[derive(Clone)]
pub struct HitCast {
    pub data: Ptr,
    pub level: Ptr,
    pub lvl: i32,
    /// projectile +0x28 / +0x2c, passed to the ctor for the level's words
    pub w28: i32,
    pub w2c: i32,
    pub x: i32,
    pub y: i32,
    pub words: Vec<Word>,
    pub after: After,
}

/// What the cast's caller does with the built spell (ability_spell.rs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum After {
    Nothing,
    /// Sets up and ticks the spell once.
    Tick,
    /// `Tick` cast in a 2b spell tick: the sub-step's list-7 walk then steps it once more
    TickStep,
    /// Ticks the spell once, as one added during the spell pass is reached in the same tick.
    Step,
    /// Held by the ability as its aura.
    AuraSlot(Ptr),
    /// `AuraSlot` cast in a 2b spell tick: the sub-step's list-7 walk steps it once
    AuraSlotStep(Ptr),
    /// the character's +0x1b0 holds it (troop_aura.rs)
    TroopAura(Ptr),
}

impl After {
    /// The follow-up once the sub-step's list-7 walk will reach the spell: one more step.
    pub fn reach_2b(self) -> After {
        match self {
            After::Tick => After::TickStep,
            After::AuraSlot(ab) => After::AuraSlotStep(ab),
            a => a,
        }
    }

    /// The follow-up of a cast made in the first tick of a spell built with `by`: `Tick` alone ran outside the
    /// list-7 walk, so the chained spell gets no step from it.
    pub fn cast_by(self, by: After) -> After {
        if (self, by) == (After::Step, After::Tick) { After::Nothing } else { self }
    }
}

pub trait HitSpellCalls {
    /// The spell's GlobalID by its data head (0 when not known).
    fn data_gid(&mut self, data: Ptr) -> u32;
    /// The SpellData of a GlobalID (ProjectileData +0xa0 is served as one).
    fn spell_data(&mut self, gid: u32) -> Ptr;
    /// An ability's PoisonOnHitSpell (level data +0xa8) GlobalID, by its SpecialAbilityData and level.
    fn poison_spell_gid(&mut self, ab: Ptr) -> R<u32>;
    /// A spell data column looked up by id, for spell data not otherwise loaded.
    fn spell_column(&mut self, gid: u32, off: u64, level: i32, what: &str) -> R<i32>;
    /// Town Hall level of the attacking player, from 0, and the number of Town Hall levels.
    fn attacker_town_hall(&mut self) -> R<(i32, i32)>;
    /// The allocator and add of a cast spell. Without one the arrive stops here.
    fn cast_hit_spell(&mut self, cast: HitCast) -> R<()>;
    /// True when the caller finishes the arrival after adding what the hit released, so that a bounce can pick the
    /// children of a killed unit.
    fn leave_tail(&mut self, p: Ptr) -> bool;
    /// Whether ability `ab`'s aura is cast but not yet built (its +0x28 is written after the build).
    fn aura_pending(&mut self, ab: Ptr) -> bool;
    /// The targeted spell's TargetedProjectile at its pick (spell_target.rs `projectile`).
    fn targeted_projectile(&mut self, spell: Ptr, target: Ptr) -> R<()>;
    /// Throws the debris around the spell (spell_debris.rs `throw_debris`).
    fn throw_debris(&mut self, spell: Ptr, damage: i32, radius: i32) -> R<()>;
    fn summon_troops(&mut self, pulse: super::spell_summon::Summon) -> R<()>;
    /// The characters a Recall pulse held, in order (the spell +0x178 list, heap; spell_recall.rs `recall`).
    fn recall_held(&mut self, spell: Ptr, held: Vec<Ptr>);
    /// Hands the spell's recalled units to the recall list of its side.
    fn recall_handed(&mut self, spell: Ptr);
    /// A recall ability hands over its list as soon as it activates.
    fn recall_ability(&mut self, ab: Ptr, held: Vec<Ptr>) -> R<()>;
    /// Puts the owner first in the recall list and `back` last.
    fn recall_close(&mut self, ab: Ptr, owner: Ptr, back: Vec<Ptr>) -> R<()>;
}

/// `early` marks a forced end of the projectile.
pub fn cast(c: &mut (impl Mem + HitSpellCalls), p: Ptr, early: bool) -> R<()> {
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    let mut data = c.ptr(p, 0x1a0, "proj+0x1a0 HitSpell")?;
    let lvl = c.i32(p, 0x1a8, "proj+0x1a8 HitSpell level")?;
    let mut words: Vec<Word> = Vec::new();
    // ProjectileData +0xa0 is served as the SpellData's GlobalID (overlay_data.py)
    let own = c.i32(def, 0xa0, "ProjectileData+0xa0 HitSpell")? as u32;
    if c.data_gid(data) == 0 {
        // An unavailable spell falls back to the projectile's own data.
        data = c.spell_data(own);
    } else if c.data_gid(data) != own {
        words.push((0x1f8, 8, data));
    }
    if lvl != c.i32(def, 0xa8, "ProjectileData+0xa8 HitSpellLevel")? {
        words.extend([(0x200, 4, lvl as u32 as u64), (0x204, 1, 1)]);
    }
    let t = c.ptr(p, 0x168, "proj+0x168 target")?;
    let at_target = c.u8(def, 0x93, "ProjectileData+0x93")? == 0 && !early && c.u8(def, 0x92, "ProjectileData+0x92 tracks")? != 0;
    let (px, py) = (c.i32(p, 0x20, "proj+0x20 x")?, c.i32(p, 0x24, "proj+0x24 y")?);
    let (sx, sy) = match (at_target, t) {
        (true, 0) => (c.i32(p, 0x170, "proj+0x170 aim x")? >> 3, c.i32(p, 0x174, "proj+0x174 aim y")? >> 3),
        (true, t) => (x(c, t)?, y(c, t)?),
        (false, _) => (px, py),
    };
    let team = c.i32(p, 0x1c8, "proj+0x1c8 team")?;
    words.push((0x150, 4, team as u32 as u64));
    if c.level_word(data, 0x3e0, 0, "SpellData +0x3e0 ConeAngle")? > 0 {
        words.push((0x1a8, 4, direction(c, p, (px, py))? as u32 as u64));
    }
    let layer = c.i32(p, 0x1e8, "proj+0x1e8 layer")?;
    let height = c.i32(p, 0x1c0, "proj+0x1c0 height")?;
    if c.u8(def, 0x95, "ProjectileData+0x95 HitSpellInheritAffectType")? != 0 {
        words.extend([(0x1ac, 4, layer as u32 as u64), (0x1b0, 4, (height.wrapping_mul(-7) / 10) as u32 as u64)]);
    } else if c.u8(def, 0x96, "ProjectileData+0x96 HitSpellEffectAtAirTargetHeight")? != 0 && layer == 0 {
        words.push((0x1b4, 4, height as u32 as u64));
    }
    let parent = if c.u8(def, 0xac, "ProjectileData+0xac SpellsBoostedByParent")? != 0 { c.i32(p, 0x29c, "proj+0x29c boost")? } else { 0 };
    let boost = parent.wrapping_add(c.i32(p, 0x2a0, "proj+0x2a0")?);
    if boost != 0 {
        words.push((0x1bc, 4, boost as u32 as u64));
    }
    let src = c.ptr(p, 0x158, "proj+0x158 source")?;
    if src != 0 && c.get_type(src)? == 1 && c.u8(src, 0x18f, "char+0x18f")? != 0 {
        words.push((0x1a4, 4, c.i32(src, 0x1d0, "char+0x1d0")?.max(0) as u32 as u64));
    }
    let cc = c.ptr(p, 0x2b0, "proj+0x2b0 CC share")?;
    let n = c.i32(p, 0x2b8, "proj+0x2b8 CC count")?;
    if cc != 0 && n >= 0 {
        words.extend([(0x1e8, 8, cc), (0x1f0, 4, n as u32 as u64), (0x1f4, 4, 1)]);
    }
    let level = c.ptr(p, 8, "proj+0x8 level")?;
    let (w28, w2c) = (c.i32(p, 0x28, "proj+0x28")?, c.i32(p, 0x2c, "proj+0x2c village type")?);
    c.cast_hit_spell(HitCast { data, level, lvl, w28, w2c, x: sx, y: sy, words, after: After::Nothing })
}

/// The bearing of the projectile's flight, 0 for none.
fn direction(c: &mut impl Mem, p: Ptr, (px, py): (i32, i32)) -> R<i32> {
    let mut v = (px.wrapping_sub(c.i32(p, 0x224, "proj+0x224 launch x")?), py.wrapping_sub(c.i32(p, 0x228, "proj+0x228 launch y")?));
    let src = c.ptr(p, 0x158, "proj+0x158 source")?;
    if v == (0, 0) && src != 0 {
        v = (px.wrapping_sub(x(c, src)?), py.wrapping_sub(y(c, src)?));
    }
    Ok(atan2deg(set_length(v, 0x200)))
}

/// The cast on the spell's allocator answers `b`, added to ObjMgr `mgr`.
pub fn build(c: &mut impl Mem, b: &Born, h: &HitCast, mgr: Ptr) -> R<()> {
    let sp = b.ch;
    spell_ctor(c, b, &Cast { data: h.data, level: h.level, lvl: h.lvl, x: h.x, y: h.y })?;
    w32(c, sp + 0x28, h.w28)?;
    w32(c, sp + 0x2c, h.w2c)?;
    w32(c, sp + 0x20, h.x)?;
    w32(c, sp + 0x24, h.y)?;
    for &(off, n, v) in &h.words {
        match n {
            1 => w8(c, sp + off, v as u8)?,
            4 => w32(c, sp + off, v as u32 as i32)?,
            _ => w64(c, sp + off, v)?,
        }
    }
    add_spell(c, sp, mgr)
}
