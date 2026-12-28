//! The aura spells a character or building carries: adding, removing and clearing them when it dies.
use super::mem::{Mem, Ptr, R, missing};
use super::object::modifier_lookup;

/// Offsets of the list's entries, capacity and count.
fn list(c: &mut impl Mem, owner: Ptr) -> R<(u64, u64, u64)> {
    Ok(if c.get_type(owner)? == 0 { (0x190, 0x198, 0x19c) } else { (0x1b8, 0x1c0, 0x1c4) })
}

/// Falls back to the abilities' aura spells, in ability order, when the list itself is unavailable and their number
/// matches its count.
pub fn gear_auras(c: &mut impl Mem, ch: Ptr) -> R<Vec<Ptr>> {
    members(c, ch, |_, _| false)
}

/// `gear_auras` where `pending(ability)` names a cast of this sub-step whose spell is not built yet: the client
/// appended it at the cast, so it counts as a member, read as 0.
pub fn members<C: Mem>(c: &mut C, ch: Ptr, pending: impl Fn(&mut C, Ptr) -> bool) -> R<Vec<Ptr>> {
    let (entries, _, count) = list(c, ch)?;
    let n = c.i32(ch, count, "carried aura count")?;
    if n < 1 {
        return Ok(Vec::new());
    }
    match c.ptr_list(ch, entries, count, "carried auras") {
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
    let (_, capacity, count) = list(c, owner)?;
    let n = c.i32(owner, count, "carried aura count")?;
    if n == c.i32(owner, capacity, "carried aura capacity")? {
        let grown = if n.wrapping_mul(2) != 0 { n.wrapping_mul(2) } else { 5 };
        if n < grown {
            c.set_i32(owner, capacity, grown, "carried aura capacity")?;
        }
    }
    c.set_i32(owner, count, n.wrapping_add(1), "carried aura count")
}

/// Removing a spell that is not in the list changes nothing.
pub fn remove(c: &mut impl Mem, ch: Ptr, spell: Ptr) -> R<()> {
    if !gear_auras(c, ch)?.contains(&spell) {
        return Ok(());
    }
    let (_, _, count) = list(c, ch)?;
    let n = c.i32(ch, count, "carried aura count")?;
    c.set_i32(ch, count, n - 1, "carried aura count")
}

/// Removes every aura of the list.
pub fn clear(c: &mut impl Mem, owner: Ptr) -> R<()> {
    let auras = gear_auras(c, owner)?;
    if auras.is_empty() {
        return Ok(());
    }
    let abs = abilities(c, owner)?;
    for sp in auras {
        for &ab in &abs {
            drop_spell(c, ab, sp)?;
        }
    }
    let (_, _, count) = list(c, owner)?;
    c.set_i32(owner, count, 0, "carried aura count")
}

/// Removes every gear aura, then the troop aura and any second aura that is due to end.
pub fn teardown(c: &mut impl Mem, ch: Ptr) -> R<()> {
    clear(c, ch)?;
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
