//! Rules for which objects are born and freed, including how dead summons leave their parent's list.
use crate::image::Image;
use crate::mem::ADDR_MASK;

const CHARACTER: u8 = 0;

fn word(fr: &Image, a: u64, n: usize) -> Option<u64> {
    let (b, _, by) = fr.holding(a)?;
    let o = (a - b) as usize;
    (o + n <= by.len()).then(|| by[o..o + n].iter().rev().fold(0u64, |v, x| v << 8 | *x as u64))
}

fn poke(fr: &mut Image, a: u64, v: u64, n: usize) {
    for i in 0..n {
        fr.poke(a + i as u64, (v >> (8 * i)) as u8);
    }
}

/// Characters that died this sub-step and have not yet run their dead logic.
pub fn dying(fr: &Image) -> Vec<u64> {
    fr.objs.of_pool(CHARACTER).filter(|(_, o)| o.bytes.len() >= 0x1f0
        && u32::from_le_bytes(o.bytes[0x130..0x134].try_into().unwrap()) == 0)
        .filter(|(a, _)| dead(fr, **a))
        .map(|(a, _)| *a).collect()
}

/// Hitpoints +0x20 ≤ 0 (a character without a hitpoint component is never dead here).
fn dead(fr: &Image, ch: u64) -> bool {
    let hp = word(fr, ch + 0x48, 8).unwrap_or(0) & ADDR_MASK;
    hp != 0 && word(fr, hp + 0x20, 4).is_some_and(|h| h as i32 <= 0)
}

/// Summoned characters (+0x1e8 set) alive before 3c.
pub fn summoned_alive(fr: &Image) -> Vec<u64> {
    fr.objs.of_pool(CHARACTER).filter(|(_, o)| o.bytes.len() >= 0x1f0)
        .filter(|(a, _)| word(fr, **a + 0x1e8, 8).is_some_and(|p| p & ADDR_MASK != 0) && !dead(fr, **a))
        .map(|(a, _)| *a).collect()
}

/// Removes dead character `gone` from its parent's summon count. Its own children still name it as parent until it is
/// freed.
pub fn unlist(fr: &mut Image, gone: u64) {
    if fr.objs.get(&gone).is_none_or(|o| o.pool != CHARACTER || o.bytes.len() < 0x1f0) {
        return;
    }
    let parent = word(fr, gone + 0x1e8, 8).unwrap_or(0) & ADDR_MASK;
    if parent == 0 || fr.objs.get(&parent).is_none_or(|o| o.pool != CHARACTER) {
        return;
    }
    let live = word(fr, parent + 0x164, 4).unwrap_or(0) as i32;
    if live > 0 {
        super::summon_list::drop_listed(fr, parent, gone, live);
        poke(fr, parent + 0x164, (live - 1) as u32 as u64, 4);
    }
}
