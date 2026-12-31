//! Keeps the units held by the Recall spell and recall abilities so they can be deployed again.
use super::env::BattleEnv;
use super::env_shot::RUN_HEAP;
use super::birth::{PlaceCmd, level_mgr, stage};
use super::tally::Tally;
use crate::image::{Image, Obj};
use crate::mem::Ptr;
use crate::memory::{Memory, Overlay};
use crate::recall_redeploy::redeploy;

pub const RECALL: i32 = 7760;
const KEY: u64 = 6;
/// Header bit: a tag word (the recall ability) follows. Spell lists have none, so their records stay as they were.
const TAGGED: u64 = 1 << 40;

/// A Recall list event of a sub-step (env.rs `recalls`).
pub enum RecallOp {
    /// A Recall spell's list (spell, side once the spell ends and hands it over, characters).
    Spell(Ptr, Option<u8>, Vec<Ptr>),
    /// A recall ability's list, handed over on side 0 at its activation (ability, characters).
    Ability(Ptr, Vec<Ptr>),
    /// The ability's deactivation: its owner goes first, `back` last (ability, owner, back).
    Close(Ptr, Ptr, Vec<Ptr>),
}

struct List {
    side: u8,
    tag: Option<Ptr>,
    chars: Vec<Ptr>,
}

fn lists(img: &Image, mgr: Ptr) -> Vec<List> {
    let Some(o) = img.synth.get(&(mgr | KEY)) else { return Vec::new() };
    let words: Vec<u64> = o.bytes.chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let n = (words[i] & 0xffff_ffff) as usize;
        let tag = (words[i] & TAGGED != 0).then(|| words.get(i + 1).copied().unwrap_or(0));
        let at = i + 1 + tag.is_some() as usize;
        out.push(List { side: (words[i] >> 32) as u8, tag, chars: words[at.min(words.len())..(at + n).min(words.len())].to_vec() });
        i = at + n;
    }
    out
}

/// The units waiting to be deployed again: (index among its side's lists, side, characters) of each list that has some.
pub(super) fn waiting(img: &Image) -> Vec<(u32, u8, Vec<Ptr>)> {
    let Some((_, mgr)) = level_mgr(img) else { return Vec::new() };
    let mut count = [0u32; 256];
    let mut out = Vec::new();
    for l in lists(img, mgr) {
        let n = &mut count[l.side as usize];
        if !l.chars.is_empty() {
            out.push((*n, l.side, l.chars));
        }
        *n += 1;
    }
    out
}

/// Whether `cmd` would place its list now: a trial whose writes are dropped.
pub(super) fn redeployable(img: &Image, overlay: &Overlay, cmd: &PlaceCmd) -> bool {
    let Some((level, _)) = level_mgr(img) else { return false };
    waiting(img).into_iter().find(|l| (l.0, i32::from(l.1)) == (cmd.data, cmd.level)).is_some_and(|(_, _, chars)| {
        BattleEnv::new(Memory::new(img, overlay, None)).attempt(|c| redeploy(c, level, &chars, cmd.x, cmd.y)).unwrap_or(false)
    })
}

/// Whether any recalled unit is still waiting to be deployed again.
pub(super) fn any_recalled(img: &Image, mgr: Ptr) -> bool {
    lists(img, mgr).iter().any(|l| !l.chars.is_empty())
}

fn store(img: &mut Image, mgr: Ptr, all: &[List]) {
    let mut bytes = Vec::new();
    for l in all {
        let head = (u64::from(l.side) << 32) | l.chars.len() as u64 | if l.tag.is_some() { TAGGED } else { 0 };
        bytes.extend_from_slice(&head.to_le_bytes());
        l.tag.iter().chain(&l.chars).for_each(|c| bytes.extend_from_slice(&c.to_le_bytes()));
    }
    img.synth.insert(mgr | KEY, Obj::new(RUN_HEAP, bytes));
}

/// Stores this sub-step's recalled units, once their spell has ended, and closes recall abilities.
pub(super) fn hand_over(img: &mut Image, recalls: Vec<RecallOp>) {
    let Some((_, mgr)) = level_mgr(img) else { return };
    let mut all = lists(img, mgr);
    let mut changed = false;
    for op in recalls {
        match op {
            RecallOp::Spell(_, None, _) => continue,
            RecallOp::Spell(_, Some(side), chars) => all.push(List { side, tag: None, chars }),
            RecallOp::Ability(ab, chars) => all.push(List { side: 0, tag: Some(ab), chars }),
            RecallOp::Close(ab, owner, back) => {
                let Some(l) = all.iter_mut().rev().find(|l| l.tag == Some(ab)) else { continue };
                l.chars.insert(0, owner);
                l.chars.extend(back);
            }
        }
        changed = true;
    }
    if changed {
        store(img, mgr, &all);
    }
}

/// Command 7760 of sub-step `cmd.sub`: list `cmd.data` of side `cmd.level` placed at (x, y); its count becomes 0.
pub(super) fn run_recall(img: &mut Image, cmd: &PlaceCmd, overlay: &Overlay, tally: &mut Tally) {
    let Some((level, mgr)) = level_mgr(img) else { return tally.lost("recall redeploy", "no level / ObjMgr") };
    let mut all = lists(img, mgr);
    let side = cmd.level as u8;
    let Some(at) = all.iter().enumerate().filter(|(_, l)| l.side == side).nth(cmd.data as usize).map(|(k, _)| k) else {
        return tally.tick("recall redeploy: no such list");
    };
    let chars = all[at].chars.clone();
    let mut placed = false;
    let r = stage(img, overlay, |c| redeploy(c, level, &chars, cmd.x, cmd.y).map(|p| placed = p));
    match r {
        Ok(()) if placed => {
            all[at].chars.clear();
            store(img, mgr, &all);
            tally.tick("recall redeploy: placed");
        }
        Ok(()) => tally.tick("recall redeploy: refused"),
        Err(e) => tally.lost("recall redeploy", &e.0),
    }
}
