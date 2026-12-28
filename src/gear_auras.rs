//! A character's list of gear aura spells: adding, removing and clearing them when it dies.
use super::mem::{Mem, Ptr, R, missing};
use super::object::modifier_lookup;

const COUNT: u64 = 0x1c4;

/// Falls back to the abilities' aura spells, in ability order, when the list itself is unavailable and their number
/// matches its count.
pub fn gear_auras(c: &mut impl Mem, ch: Ptr) -> R<Vec<Ptr>> {
    members(c, ch, |_, _| false)
}

/// `gear_auras` where `pending(ability)` names a cast of this sub-step whose spell is not built yet: the client
/// appended it at the cast, so it counts as a member, read as 0.
pub fn members<C: Mem>(c: &mut C, ch: Ptr, pending: impl Fn(&mut C, Ptr) -> bool) -> R<Vec<Ptr>> {
    let n = c.i32(ch, COUNT, "char+0x1c4 gear aura count")?;
    if n < 1 {
        return Ok(Vec::new());
    }
    match c.ptr_list(ch, 0x1b8, COUNT, "char+0x1b8 gear auras") {
        Ok(l) => Ok(l),
        Err(e) => {
            let mut l = Vec::new();
            for ab in abilities(c, ch)? {
                let s = c.ptr(ab, 0x28, "ability+0x28 aura spell")?;
                if s != 0 || pending(c, ab) {
                    l.push(s);
                }
            }
            if l.len() as i32 != n {
                return Err(e);
            }
            Ok(l)
        }
    }
}

fn abilities(c: &mut impl Mem, ch: Ptr) -> R<Vec<Ptr>> {
    let comp = modifier_lookup(c, ch)?;
    if comp == 0 {
        return Ok(Vec::new());
    }
    c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")
}

/// vt+0x1e0's append: count + 1, capacity grown to max(2·n, 5) when full.
pub fn push(c: &mut impl Mem, owner: Ptr) -> R<()> {
    let n = c.i32(owner, COUNT, "char+0x1c4 gear aura count")?;
    if n == c.i32(owner, 0x1c0, "char+0x1c0 gear aura capacity")? {
        let grown = if n.wrapping_mul(2) != 0 { n.wrapping_mul(2) } else { 5 };
        if n < grown {
            c.set_i32(owner, 0x1c0, grown, "char+0x1c0 gear aura capacity")?;
        }
    }
    c.set_i32(owner, COUNT, n.wrapping_add(1), "char+0x1c4 gear aura count")
}

/// Removing a spell that is not in the list changes nothing.
pub fn remove(c: &mut impl Mem, ch: Ptr, spell: Ptr) -> R<()> {
    if !gear_auras(c, ch)?.contains(&spell) {
        return Ok(());
    }
    let n = c.i32(ch, COUNT, "char+0x1c4 gear aura count")?;
    c.set_i32(ch, COUNT, n - 1, "char+0x1c4 gear aura count")
}

/// Removes every gear aura, then the troop aura and any second aura that is due to end.
pub fn teardown(c: &mut impl Mem, ch: Ptr) -> R<()> {
    let list = gear_auras(c, ch)?;
    if !list.is_empty() {
        let abs = abilities(c, ch)?;
        for sp in list {
            for &ab in &abs {
                drop_spell(c, ab, sp)?;
            }
        }
        c.set_i32(ch, COUNT, 0, "char+0x1c4 gear aura count")?;
    }
    if c.ptr(ch, 0x1b0, "char+0x1b0 aura")? != 0 {
        c.write(ch + 0x1b0, 8, 0, "char+0x1b0 aura")?;
    }
    let third = c.ptr(ch, 0x1c8, "char+0x1c8 aura")?;
    if third != 0 && c.u8(third, 0x15e, "spell+0x15e")? != 0 {
        c.write(ch + 0x1c8, 8, 0, "char+0x1c8 aura")?;
    }
    Ok(())
}

/// Clears the ability's link to a removed aura spell.
fn drop_spell(c: &mut impl Mem, ab: Ptr, sp: Ptr) -> R<()> {
    if c.ptr(ab, 0x28, "ability+0x28 aura spell")? == sp {
        c.write(ab + 0x28, 8, 0, "ability+0x28 aura spell")?;
    }
    if c.ptr(ab, 0xc0, "ability+0xc0")? != 0 {
        return missing("unsupported ability+0xc0 table in gear auras");
    }
    Ok(())
}
