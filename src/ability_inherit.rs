//! A spawned child inherits the spell-given abilities its parent has active or pending.
use super::ability_activate::{lv_u8, resets_target, retarget_reset};
use super::char_ctor::cdata;
use super::mem::{Mem, Ptr, R};
use super::object::modifier_lookup;

/// CharacterData +0x435 InheritSpecialAbilities
const INHERITS: u64 = 0x435;

/// Returns the parent's ability component when `child_data` inherits from it.
pub fn inherits_from(c: &mut impl Mem, parent: Ptr, child_data: Ptr) -> R<Option<Ptr>> {
    if c.u8(parent, 0x18f, "char+0x18f timed")? != 0
        || cdata(c, child_data, INHERITS, "CharacterData+0x435 InheritSpecialAbilities")? == 0 {
        return Ok(None);
    }
    let m = modifier_lookup(c, parent)?;
    Ok((m != 0).then_some(m))
}

/// The parent's abilities that were given by a spell or are active or pending, in list order.
pub fn inheritable(c: &mut impl Mem, from: Ptr) -> R<Vec<Ptr>> {
    let mut out = Vec::new();
    for a in c.ptr_list(from, 0x18, 0x24, "modifier abilities")? {
        if a == 0 || c.u8(a, 0xcb, "ability+0xcb given")? == 0 {
            continue;
        }
        let live = c.u8(a, 0xca, "ability+0xca active")? != 0 || c.u8(a, 0xcc, "ability+0xcc pending")? != 0;
        if live && c.ptr(a, 0x10, "ability+0x10 level data")? != 0 {
            out.push(a);
        }
    }
    Ok(out)
}

/// The child's ability of `src`'s data (+0x10) and level (+0x58) among `held`, the first one.
pub fn same_ability(c: &mut impl Mem, held: &[Ptr], src: Ptr) -> R<Option<Ptr>> {
    let (d, lvl) = (c.ptr(src, 0x10, "ability+0x10 level data")?, c.i32(src, 0x58, "ability+0x58 level")?);
    for &a in held {
        if c.ptr(a, 0x10, "ability+0x10 level data")? == d && c.i32(a, 0x58, "ability+0x58 level")? == lvl {
            return Ok(Some(a));
        }
    }
    Ok(None)
}

/// An active ability takes over the source's clock when the source has run for less time.
pub fn refresh(c: &mut impl Mem, dst: Ptr, src: Ptr) -> R<()> {
    if c.u8(dst, 0xca, "ability+0xca active")? == 0 || c.u8(dst, 0xcb, "ability+0xcb given")? == 0 {
        return Ok(());
    }
    if c.u8(src, 0xca, "ability+0xca active")? == 0 && c.u8(src, 0xcc, "ability+0xcc pending")? == 0 {
        return Ok(());
    }
    let (dt, da) = (c.i32(dst, 0xf0, "ability+0xf0 clock")?, c.i32(dst, 0x100, "ability+0x100 activated at")?);
    let (st, sa) = (c.i32(src, 0xf0, "ability+0xf0 clock")?, c.i32(src, 0x100, "ability+0x100 activated at")?);
    if da < 0 || sa < 0 || st.wrapping_sub(sa) >= dt.wrapping_sub(da) {
        return Ok(());
    }
    let cd = c.i32(src, 0x104, "ability+0x104 cooldown start")?;
    c.set_i32(dst, 0xf0, st, "ability+0xf0 clock")?;
    c.set_i32(dst, 0x100, sa, "ability+0x100 activated at")?;
    c.set_i32(dst, 0x104, cd, "ability+0x104 cooldown start")
}

/// An active copy may also make its owner drop its target.
pub fn copy_state(c: &mut impl Mem, dst: Ptr, src: Ptr) -> R<()> {
    let given = c.u8(src, 0xcb, "ability+0xcb given")?;
    c.write(dst + 0xcb, 1, given as u64, "ability+0xcb given")?;
    let live = c.u8(src, 0xca, "ability+0xca active")? != 0 || c.u8(src, 0xcc, "ability+0xcc pending")? != 0;
    c.write(dst + 0xca, 1, live as u64, "ability+0xca active")?;
    for (off, what) in [(0xf0, "ability+0xf0 clock"), (0x114, "ability+0x114 activations"),
                        (0x100, "ability+0x100 activated at"), (0x104, "ability+0x104 cooldown start"),
                        (0xd8, "ability+0xd8")] {
        let v = c.i32(src, off, what)?;
        c.set_i32(dst, off, v, what)?;
    }
    if live && (lv_u8(c, dst, 0x2d8)? != 0 || resets_target(c, dst)?) {
        retarget_reset(c, dst)?;
    }
    Ok(())
}
