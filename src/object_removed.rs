//! What happens when an object leaves the battle: every remaining object and component drops its references to it.
use super::mem::{Mem, Ptr, R};

fn let_go(c: &mut impl Mem, at: Ptr, off: u64, obj: Ptr, what: &str) -> R<bool> {
    let held = c.ptr(at, off, what)? == obj;
    if held {
        c.write(at + off, 8, 0, what)?;
    }
    Ok(held)
}

/// A shot that drops its target out of range also loses it when the shooter leaves. The removed object's first entry in
/// the hit list is zeroed in place.
pub fn projectile_removed(c: &mut impl Mem, pr: Ptr, obj: Ptr) -> R<()> {
    let_go(c, pr, 0x168, obj, "projectile+0x168 unit")?;
    if let_go(c, pr, 0x158, obj, "projectile+0x158 source")? && c.u8(pr, 0x282, "projectile+0x282")? != 0 {
        c.write(pr + 0x282, 1, 0, "projectile+0x282")?;
        c.write(pr + 0x168, 8, 0, "projectile+0x168 unit")?;
    }
    let list = c.ptr(pr, 0x290, "projectile+0x290 hit list")?;
    if list == 0 {
        return Ok(());
    }
    let Ok(hits) = c.ptr_list(list, 0, 0xc, "projectile+0x290 hit list") else { return Ok(()) };
    if let Some(i) = hits.iter().position(|&h| h == obj) {
        let data = c.ptr(list, 0, "projectile+0x290 hit list")?;
        c.write(data + 8 * i as u64, 8, 0, "projectile+0x290 hit list entry")?;
    }
    Ok(())
}

pub fn movement_removed(c: &mut impl Mem, mov: Ptr, obj: Ptr) -> R<()> {
    let_go(c, mov, 0x168, obj, "mov+0x168 follow")?;
    let_go(c, mov, 0x178, obj, "mov+0x178 explicit order")?;
    let_go(c, mov, 0x118, obj, "mov+0x118 home")?;
    Ok(())
}

pub fn spell_removed(c: &mut impl Mem, sp: Ptr, obj: Ptr) -> R<()> {
    let_go(c, sp, 0x1d0, obj, "spell+0x1d0 target")?;
    let_go(c, sp, 0x1d8, obj, "spell+0x1d8 target")?;
    Ok(())
}

/// `listed` means `obj` is on the summon list.
pub fn character_removed(c: &mut impl Mem, ch: Ptr, obj: Ptr, listed: bool) -> R<()> {
    let_go(c, ch, 0x1e8, obj, "char+0x1e8 parent")?;
    let live = c.i32(ch, 0x164, "char+0x164 live summons")?;
    if listed && live > 0 {
        drop_listed(c, ch, obj, live)?;
        c.set_i32(ch, 0x164, live - 1, "char+0x164 live summons")?;
    }
    Ok(())
}

/// Returns the index of `obj` and the entries after it moved down one. The last word keeps its old value.
pub fn shifted(entries: &[Ptr], obj: Ptr) -> Option<(usize, Vec<Ptr>)> {
    let i = entries.iter().position(|&e| e == obj)?;
    Some((i, entries[i + 1..].to_vec()))
}

/// `obj`'s entry out of `ch`'s first `live` summon list entries, where the run holds the buffer.
fn drop_listed(c: &mut impl Mem, ch: Ptr, obj: Ptr, live: i32) -> R<()> {
    let buf = c.ptr(ch, 0x158, "char+0x158 summon list")?;
    if buf == 0 {
        return Ok(());
    }
    let Ok(entries) = (0..live as u64).map(|i| c.ptr(buf, 8 * i, "summon list entry")).collect::<R<Vec<Ptr>>>()
    else { return Ok(()) };
    for (j, e) in shifted(&entries, obj).map_or(Vec::new(), |(i, rest)| rest.into_iter().enumerate()
        .map(|(j, e)| (i + j, e)).collect()) {
        c.write(buf + 8 * j as u64, 8, e, "summon list entry")?;
    }
    Ok(())
}
