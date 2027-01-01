//! Construction of a new character with its hitpoint, combat and movement components.
use super::image::Image;
use super::mem::{Mem, Ptr, R, missing};
use super::step::{DEF_SIEGE, KILL_SWITCHES};

pub const VT_CHARACTER: u64 = 0x188aa08;
pub const VT_COMBAT: u64 = 0x188c510;
const VT_HITPOINT: u64 = 0x188ca88;
const VT_MOVEMENT: u64 = 0x188cc90;
const VT_BASE_HEAP: u64 = 0x188b228;
const VT_FILTER: u64 = 0x188c7f0;

/// Component type ids (vt+0x28): addComponent stores the component at owner +0x38 + 8·type.
const COMBAT: u64 = 1;
const HITPOINT: u64 = 2;
pub(super) const MOVEMENT: u64 = 4;

/// Where the per-level character arrays are served.
pub const CHAR_LEVEL: u64 = 0x10700;

#[derive(Clone, Copy)]
pub struct Born<'a> {
    pub ch: Ptr,
    pub combat: Ptr,
    pub hp: Ptr,
    pub mov: Ptr,
    /// the 8-byte heap object base_ctor allocates at +0x10
    pub heap10: Ptr,
    pub delta: u64,
    /// The allocator's answers, read only by `addr`.
    pub dump: &'a dyn HeapWords,
}

/// Supplies the heap buffers and static data a constructor refers to.
pub trait HeapWords {
    fn word(&self, a: Ptr) -> Option<u64>;

    /// The level row ability `at` (+0x18) of SpecialAbilityData `gid` at level index `lvl` points at.
    fn row(&self, at: Ptr, _gid: u32, _lvl: i32) -> Option<u64> {
        self.word(at + 0x18)
    }
}

/// Neither value is game state.
impl HeapWords for Image {
    fn word(&self, a: Ptr) -> Option<u64> {
        let (base, _, b) = self.holding(a)?;
        let o = usize::try_from(a - base).ok()?;
        b.get(o..o + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap()))
    }
}

impl Born<'_> {
    pub fn vt(&self, v: u64) -> u64 {
        v.wrapping_add(self.delta)
    }

    /// An address the client stores at `a`: a heap buffer the ctor allocates, or a static data object.
    pub fn addr(&self, a: Ptr) -> R<u64> {
        self.dump.word(a).map_or_else(|| missing("allocator or static data address (no recorded birth)"), Ok)
    }

    /// The level row of the ability built at `at` (`HeapWords::row`).
    pub fn row(&self, at: Ptr, gid: u32, lvl: i32) -> R<u64> {
        self.dump.row(at, gid, lvl).map_or_else(|| missing(format!("level row {lvl} of ability {gid}")), Ok)
    }
}

pub fn w8(c: &mut impl Mem, a: Ptr, v: u8) -> R<()> {
    c.write(a, 1, v as u64, "birth byte")
}

pub fn w32(c: &mut impl Mem, a: Ptr, v: i32) -> R<()> {
    c.write(a, 4, v as u32 as u64, "birth word")
}

pub fn w64(c: &mut impl Mem, a: Ptr, v: u64) -> R<()> {
    c.write(a, 8, v, "birth pointer")
}

/// CharacterData scalar at `off` (static column).
pub fn cdata(c: &mut impl Mem, data: Ptr, off: u64, what: &str) -> R<i64> {
    c.def_word(data, off, what)
}

/// CharacterData per-level array at `off`, element `level`.
pub fn clevel(c: &mut impl Mem, data: Ptr, off: u64, level: i32, what: &str) -> R<i64> {
    c.level_word(data, CHAR_LEVEL + off, level, what)
}

/// A data object's per-level column served at its own offset (SpellData rows), element `level`.
pub fn clevel_at(c: &mut impl Mem, data: Ptr, off: u64, level: i32, what: &str) -> R<i64> {
    c.level_word(data, off, level, what)
}

pub fn base_ctor(c: &mut impl Mem, b: &Born, data: Ptr, level: Ptr) -> R<()> {
    let (village, w5) = (c.i32(level, 0x490, "level+0x490 village type")?, c.i32(level, 0x49c, "level+0x49c")?);
    if village > 1 {
        return missing("unsupported village type > 1");
    }
    w64(c, b.heap10, b.vt(VT_BASE_HEAP))?;
    w64(c, b.ch + 0x8, level)?;
    w64(c, b.ch + 0x10, b.heap10)?;
    w64(c, b.ch + 0x18, data)?;
    w32(c, b.ch + 0x28, w5)?;
    w32(c, b.ch + 0x2c, village)
}

pub fn component(c: &mut impl Mem, comp: Ptr, vt: u64, owner: Ptr) -> R<()> {
    w64(c, comp, vt)?;
    w64(c, comp + 0x8, owner)?;
    w8(c, comp + 0x10, 1)
}

/// Also sets the component type's bit on the owner.
pub fn add_component(c: &mut impl Mem, owner: Ptr, comp: Ptr, ty: u64) -> R<()> {
    w64(c, owner + 0x38 + 8 * ty, comp)?;
    let mask = c.i32(owner, 0x34, "obj+0x34 component mask")?;
    w32(c, owner + 0x34, mask | 1 << ty)
}

/// HP is stored times 100.
pub fn hitpoint_ctor(c: &mut impl Mem, b: &Born, hp0: i32) -> R<()> {
    component(c, b.hp, b.vt(VT_HITPOINT), b.ch)?;
    w32(c, b.hp + 0x2c, 0x3c)?;
    w32(c, b.hp + 0x108, -1)?;
    for off in [0x18, 0x1c, 0x20] {
        w32(c, b.hp + off, hp0.wrapping_mul(100))?;
    }
    Ok(())
}

/// The list size depends on whether extra path cost penalties apply.
pub fn target_list(c: &mut impl Mem, b: &Born, l: Ptr) -> R<()> {
    target_list_at(c, l, &|a| b.addr(a))
}

/// `target_list` with the heap arrays at +0x0 / +0x8 from `heap`.
pub fn target_list_at(c: &mut impl Mem, l: Ptr, heap: &impl Fn(Ptr) -> R<u64>) -> R<()> {
    let n = if c.global_i32(0x628)? < 1 { c.global_i32(0x498)? } else { c.global_i32(0x49c)? };
    let dist = c.global_i32(0x244)?;
    w32(c, l + 0x10, dist)?;
    w32(c, l + 0x18, n)?;
    w64(c, l, heap(l)?)?;
    w64(c, l + 8, heap(l + 8)?)
}

pub fn combat_reset(c: &mut impl Mem, comb: Ptr) -> R<()> {
    for off in [0x41c, 0x440, 0x448, 0x450, 0x42c, 0x458, 0x330, 0x394] {
        w64(c, comb + off, u64::MAX)?;
    }
    for off in [0x418, 0x424, 0x428, 0x434, 0x438, 0x460, 0x43c, 0x390, 0x39c, 0x464] {
        w32(c, comb + off, -1)?;
    }
    w32(c, comb + 0x24, 1)?;
    w32(c, comb + 0x238, 100)
}

fn combat_ctor(c: &mut impl Mem, b: &Born, data: Ptr) -> R<()> {
    combat_base(c, b)?;
    let comb = b.combat;
    let secondary = cdata(c, data, 0x125, "CharacterData +0x125 IsSecondaryTroop")? != 0;
    if secondary || cdata(c, data, DEF_SIEGE, "CharacterData siege (vt+0xc0 == 3)")? != 0 {
        w32(c, comb + 0x240, 1)?;
    }
    let b126 = cdata(c, data, 0x126, "CharacterData +0x126")?;
    w8(c, comb + 0x293, b126 as u8)
}

/// The part of combat construction shared with buildings.
pub fn combat_base(c: &mut impl Mem, b: &Born) -> R<()> {
    let comb = b.combat;
    component(c, comb, b.vt(VT_COMBAT), b.ch)?;
    for l in [0xb0, 0xd0, 0xf0] {
        target_list(c, b, comb + l)?;
    }
    w8(c, comb + 0x27e, 1)?;
    w32(c, comb + 0x292, 0x0100_0001)?;
    w64(c, comb + 0x340, b.vt(VT_FILTER))?;
    w64(c, comb + 0x348, u64::MAX)?;
    w32(c, comb + 0x350, -1)?;
    c.write(comb + 0x354, 2, 0x100, "filter +0x14")?;
    w32(c, comb + 0x4cc, 100)?;
    combat_reset(c, comb)?;
    w32(c, comb + 0x378, 2)?;
    w64(c, comb + 0x220, b.addr(comb + 0x220)?)?;
    w32(c, comb + 0x228, 0x14)?;
    w32(c, comb + 0x26c, 0x1588)
}

/// An underground unit's speed varies randomly by a global percentage.
pub(super) fn movement_ctor(c: &mut impl Mem, b: &Born, data: Ptr, under: bool) -> R<()> {
    component(c, b.mov, b.vt(VT_MOVEMENT), b.ch)?;
    w64(c, b.mov + 0x138, u64::MAX)?;
    let mut speed = cdata(c, data, 0x220, "CharacterData +0x220 Speed")? as i32;
    if under {
        let spread = c.global_i32(0x3f8)?;
        if spread > 0 {
            speed = (super::step::hash(c, b.ch, 100)? % spread + 100).wrapping_mul(speed) / 100;
        }
    }
    path_init(c, b.mov, speed)?;
    w8(c, b.mov + 0x198, under as u8)?;
    let fly = cdata(c, data, 0x230, "CharacterData +0x230 IsFlying")? as u8;
    let b3e0 = cdata(c, data, 0x3e0, "CharacterData +0x3e0")? as u8;
    w8(c, b.mov + 0x199, fly & 1)?;
    w8(c, b.mov + 0x1a2, b3e0 & 1)
}

fn path_init(c: &mut impl Mem, mov: Ptr, speed: i32) -> R<()> {
    let p = mov + 0x18;
    w64(c, p, mov)?;
    w32(c, p + 0x48, 500)?;
    w32(c, p + 0x88, (speed << 4) / 1000)?;
    let ks = c.global_i32(KILL_SWITCHES + 0x50)? as u8;
    let round = c.global_u8(0x660)?;
    w32(c, p + 0x4c, (round as i32) << 24 | (ks as i32) << 16)
}

/// An underground unit starts hidden and untargetable.
pub fn character_ctor(c: &mut impl Mem, b: &Born, data: Ptr, level: Ptr) -> R<()> {
    base_ctor(c, b, data, level)?;
    w64(c, b.ch, b.vt(VT_CHARACTER))?;
    w32(c, b.ch + 0x1f0, -1)?;
    let fly = cdata(c, data, 0x230, "CharacterData +0x230")? as u8;
    w8(c, b.ch + 0x190, fly)?;
    let hp0 = clevel(c, data, 0x168, 0, "CharacterData +0x168 Hitpoints[0]")? as i32;
    hitpoint_ctor(c, b, hp0)?;
    add_component(c, b.ch, b.hp, HITPOINT)?;
    combat_ctor(c, b, data)?;
    add_component(c, b.ch, b.combat, COMBAT)?;
    let under = cdata(c, data, 0x292, "CharacterData +0x292 IsUnderground")? != 0;
    movement_ctor(c, b, data, under)?;
    add_component(c, b.ch, b.mov, MOVEMENT)?;
    if under {
        w32(c, b.combat + 0x278, 3_600_000)?;
        w8(c, b.combat + 0x27c, 1)?;
    }
    let troops = cdata(c, data, 0x134, "CharacterData +0x134 BunkerTroops")? != 0;
    if troops {
        super::bunker_ctor::bunker_ctor(c, b, data, false)?;
    }
    if cdata(c, data, super::bunker::CARRIER, "no CharacterData carrier word")? != 0 {
        if troops {
            return missing("unsupported carrier with BunkerTroops (two bunkers)");
        }
        super::bunker_ctor::bunker_ctor(c, b, data, true)?;
    }
    Ok(())
}
