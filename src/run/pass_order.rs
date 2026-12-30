//! The orders the passes walk their lists in: combat component list 1 and the characters of GOM list 1.
use super::birth::level_mgr;
use super::guardian::guardians;
use super::pass::Entry;
use super::sub::Lists;
use super::tally::{bytes, data_gid};
use crate::image::Image;
use crate::fast_hash::FastSet as HashSet;
use crate::mem::{ADDR_MASK, Ptr};
use crate::setup::reveal::REGULAR;
use crate::unit_lists::Row;

const HIDDEN_TESLA: u32 = 1_000_019;
const HEROES: u32 = 28;

fn word(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) & ADDR_MASK
}

/// Buildings by combat address, characters by GlobalID.
fn key(e: &Entry) -> (bool, u64) {
    let ch = e.pool == 0;
    (ch, if ch { e.gid as u64 } else { e.combat })
}

/// Creation phase of a list-1 entry: buildings and traps, then the guardians and heroes (made at the level load), then
/// the Hidden Teslas (`late`: re-created at the battle switch, rule-register r64 / r66), then every later character.
fn phase(img: &Image, e: &Entry, guard: bool, late: bool) -> u8 {
    let data = data_gid(img, e.owner);
    match e.pool {
        0 if guard || data / 1_000_000 == HEROES && team(img, e.owner) == Some(1) => 1,
        0 => 3,
        _ if late && data == HIDDEN_TESLA => 2,
        _ => 0,
    }
}

/// In a regular battle the Teslas load with the level, already in place.
fn late_teslas(img: &Image) -> bool {
    !regular(img)
}

pub(super) fn regular(img: &Image) -> bool {
    level_mgr(img).and_then(|(l, _)| bytes(img, l + 0x270, 4)).is_some_and(|b| b == REGULAR.to_le_bytes())
}

/// hitpoint +0x14 of the owner (+0x48).
pub(super) fn team(img: &Image, owner: Ptr) -> Option<i32> {
    let hp = img.objs.get(&owner).filter(|o| o.bytes.len() >= 0x50).map(|o| word(&o.bytes, 0x48))?;
    bytes(img, hp + 0x14, 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}

/// Combat components in the order they were created.
pub fn order(img: &Image) -> Vec<Entry> {
    let units = img.units();
    // read first: whether there are any decides how long the list holds (unit_lists.rs)
    guardians(img);
    entries(units.order.get_or_init(|| rows(read_order(img))))
}

pub(super) fn rows(v: Vec<Entry>) -> Vec<Row> {
    v.into_iter().map(|e| (e.combat, e.owner, e.pool, e.gid)).collect()
}

pub(super) fn entries(v: &[Row]) -> Vec<Entry> {
    v.iter().map(|&(combat, owner, pool, gid)| Entry { combat, owner, pool, gid }).collect()
}

fn read_order(img: &Image) -> Vec<Entry> {
    let mut out: Vec<Entry> = img.objs.of_pools(&[0, 2, 3]).filter(|(_, o)| o.bytes.len() >= 0x48
            && o.bytes[0x34] & 2 != 0).filter_map(|(a, o)| {
        let combat = word(&o.bytes, 0x40);
        let back = img.objs.get(&combat).filter(|c| c.bytes.len() >= 0x10).map(|c| word(&c.bytes, 8));
        (back == Some(*a)).then(|| Entry { combat, owner: *a, pool: o.pool,
                                           gid: u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()) })
    }).collect();
    let (guards, late) = (guardians(img), late_teslas(img));
    out.sort_by_cached_key(|e| (phase(img, e, guards.contains_key(&e.owner), late), key(e)));
    out
}

/// Hitpoint components in creation order. Buildings keep their own order because none of their updates reads another's
/// state.
pub(super) fn hitpoint_order(img: &Image, list: &mut [Entry]) {
    let guards = guardians(img);
    list.sort_by_cached_key(|e| if e.pool == 0 { (phase(img, e, guards.contains_key(&e.owner), true), e.gid) } else { (0, 0) });
}

/// GOM list 1 in gid order: each character with its movement, None without one (a guardian inside its building).
pub(super) fn characters<'a>(l: &'a Lists, t1: &Image) -> Vec<(&'a Entry, Option<&'a Entry>)> {
    let moved: HashSet<Ptr> = l.owners.iter().map(|o| o.owner).collect();
    let still = l.clocks.chars.iter().filter(|e| !moved.contains(&e.owner) && t1.objs.contains_key(&e.owner));
    let mut walk: Vec<_> = l.owners.iter().zip(l.movers.iter().map(Some)).chain(still.map(|e| (e, None))).collect();
    walk.sort_by_key(|(o, _)| (o.gid, o.owner));
    walk
}

/// Buildings and traps with a combat component (true), and weaponless buildings that own an ability, such as a high
/// level Town Hall, in id order.
pub(super) fn structures(l: &Lists) -> Vec<(&Entry, bool)> {
    let mut walk: Vec<_> = l.combats.iter().filter(|e| e.pool != 0).map(|e| (e, true)).collect();
    for b in l.clocks.able_buildings() {
        if walk.iter().all(|(e, _)| e.owner != b.owner) {
            let at = walk.iter().position(|(e, _)| e.pool == b.pool && e.gid > b.gid).unwrap_or(walk.len());
            walk.insert(at, (b, false));
        }
    }
    walk
}
