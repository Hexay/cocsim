//! The attacker's undeployed troops, spells, siege machines, Clan Castle units and heroes. Deploys take from it and the
//! battle end check reads it.
use super::birth::{PlaceCmd, def_gid, level_mgr, stage};
use super::bunker::slots_of;
use super::cmd::Commands;
use super::tally::{Tally, bytes};
use crate::battle_end::FIGHTS;
use crate::bunker::Slot;
use crate::image::Image;
use crate::leap::DATA_HOUSING;
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::Overlay;
use crate::siege_portal::PORTAL_BUNKER;
use crate::squad_place::tile_deployable;
use crate::step::DEF_SIEGE;
use serde_json::{Value, json};

const BUNKER: u8 = 39;
const CHARACTERS: u32 = 4;
const SPELLS: u32 = 26;
pub const DEPLOY: i32 = 7962;
pub const SPELL: i32 = 7495;
pub const HERO: i32 = 7731;

/// Counts by GlobalID from the plan's `army`, or None in a run without one.
#[derive(Clone, Debug, Default)]
pub struct Army {
    units: Vec<(u32, i32)>,
    spells: Vec<(u32, i32)>,
    sieges: Vec<(u32, i32)>,
    cc: Vec<(u32, i32, i32)>,
    heroes: Vec<u32>,
    /// battle log +0x2b0: a siege was deployed; +0x1e0: Clan Castle troops were
    siege_out: bool,
    cc_out: bool,
}

fn take(v: &mut [(u32, i32)], gid: u32) -> bool {
    v.iter_mut().find(|u| u.0 == gid && u.1 > 0).map(|u| u.1 -= 1).is_some()
}

impl Army {
    pub fn from_json(v: &Value) -> Army {
        let ints = |r: &Value| r.as_array().map(|a| a.iter().filter_map(Value::as_i64).collect::<Vec<_>>());
        let rows = |k: &str| v[k].as_array().into_iter().flatten().filter_map(ints).collect::<Vec<_>>();
        let pairs = |k: &str| rows(k).iter().filter(|r| r.len() == 2).map(|r| (r[0] as u32, r[1] as i32)).collect();
        Army { units: pairs("units"), spells: pairs("spells"), sieges: pairs("sieges"),
               cc: rows("cc").iter().filter(|r| r.len() == 3).map(|r| (r[0] as u32, r[1] as i32, r[2] as i32)).collect(),
               heroes: ints(&v["heroes"]).unwrap_or_default().into_iter().map(|g| g as u32).collect(),
               ..Default::default() }
    }

    /// What is left, in the shape `from_json` reads.
    pub(super) fn to_json(&self) -> Value {
        json!({"units": self.units, "spells": self.spells, "sieges": self.sieges, "cc": self.cc, "heroes": self.heroes})
    }

    pub(super) fn is_siege(&self, overlay: &Overlay, gid: u32) -> bool {
        overlay.bdata.get(&gid).and_then(|r| r.get(&DEF_SIEGE)).is_some_and(|v| *v != 0)
    }

    /// One deploy command's unit leaves the avatar; false when it has none, or it is a second siege machine (the client
    /// refuses the command).
    pub fn deploy(&mut self, overlay: &Overlay, c: &PlaceCmd) -> bool {
        match c.ct {
            _ if c.ct.abs() == DEPLOY && self.is_siege(overlay, c.data) => {
                let taken = !self.siege_out
                    && if c.ct == DEPLOY { take(&mut self.sieges, c.data) } else { self.take_given(c.data) };
                self.siege_out |= taken;
                taken
            }
            DEPLOY => take(&mut self.units, c.data),
            SPELL => take(&mut self.spells, c.data),
            HERO => {
                let n = self.heroes.len();
                self.heroes.retain(|h| *h != c.data);
                self.heroes.len() < n
            }
            _ if c.ct == -DEPLOY || c.ct == -SPELL => self.take_given(c.data),
            _ => true,
        }
    }

    fn take_given(&mut self, gid: u32) -> bool {
        self.cc.iter_mut().find(|u| u.0 == gid && u.2 > 0).map(|u| u.2 -= 1).is_some()
    }

    /// The Clan Castle troops left are those of the bunker holding them: the portal's, else a carrier siege's.
    pub(super) fn follow(&mut self, img: &Image, overlay: &Overlay) {
        let holder = |pool: u8| img.objs.of_pool(pool).find(|(_, o)| o.bytes.get(0x79) == Some(&1)
            && o.bytes.get(0x38..0x3c) == Some(&[0; 4])).map(|(a, _)| *a);
        let Some(slots) = holder(PORTAL_BUNKER).or_else(|| holder(BUNKER)).and_then(|b| slots_of(img, b)) else { return };
        let left = slot_units(img, &slots);
        let before: i32 = self.troops(overlay).map(|u| u.2).sum();
        if left.iter().map(|u| u.2).sum::<i32>() < before {
            self.cc_out = true;
            let keep: Vec<_> = self.cc.iter().filter(|u| u.0 / 1_000_000 != CHARACTERS || self.is_siege(overlay, u.0)).copied()
                .collect();
            self.cc = keep.into_iter().chain(left).collect();
        }
    }

    fn troops<'a>(&'a self, overlay: &'a Overlay) -> impl Iterator<Item = &'a (u32, i32, i32)> {
        self.cc.iter().filter(|u| u.0 / 1_000_000 == CHARACTERS && !self.is_siege(overlay, u.0))
    }

    pub(super) fn cc_housing(&self, overlay: &Overlay) -> i32 {
        self.troops(overlay).map(|u| housing(overlay, u.0, u.1) * u.2).sum()
    }

    pub(super) fn housing_of(&self, img: &Image, overlay: &Overlay, slots: &[Slot]) -> i32 {
        slot_units(img, slots).iter().map(|u| housing(overlay, u.0, u.1) * u.2).sum()
    }

    /// Whether something undeployed keeps the battle going: a troop or spell that can fight, a siege machine while it
    /// can still be used, or a hero.
    pub(super) fn waits(&self, overlay: &Overlay) -> bool {
        let fights = |g: u32| overlay.data.get(&g).and_then(|r| r.get(&FIGHTS)).is_some_and(|v| v[0] & 2 != 0);
        let unused = !self.siege_out && !self.cc_out && self.cc_housing(overlay) == 0;
        self.units.iter().chain(&self.spells).any(|u| u.1 > 0 && fights(u.0))
            || self.cc.iter().any(|u| u.2 > 0 && u.0 / 1_000_000 == SPELLS && fights(u.0))
            || (unused && (self.sieges.iter().any(|u| u.1 > 0) || self.cc.iter().any(|u| u.2 > 0 && self.is_siege(overlay, u.0))))
            || !self.heroes.is_empty()
    }
}

/// Whether the 3×3 tiles around (tx, ty) overlap the hero flag, which blocks deploying there.
fn beside(&[x, y, w, h]: &[i32; 4], tx: i32, ty: i32) -> bool {
    (x - 1..=x + w).contains(&tx) && (y - 1..=y + h).contains(&ty)
}

/// Whether a troop can be put where `c` points: not a red tile.
pub(super) fn open_tile(img: &mut Image, overlay: &Overlay, c: &PlaceCmd, tally: &mut Tally) -> bool {
    let (tx, ty) = (c.x >> 9, c.y >> 9);
    let mut open = true;
    if let Err(e) = stage(img, overlay, |e| tile_deployable(e, tx, ty).map(|t| open = t)) {
        tally.lost("deploy tile test", &e.0);
    }
    open && !overlay.hero_flags.values().any(|f| beside(f, tx, ty))
}

/// Why the game refuses the deploy `c`: "army" (not in the army), "tile" (a red tile) or "start" (before the battle may
/// begin). An accepted one leaves `army`.
pub(super) fn refusal(img: &mut Image, overlay: &Overlay, cmds: &Commands, army: &mut Army, c: &PlaceCmd, tally: &mut Tally)
                      -> Option<&'static str> {
    if !level_mgr(img).and_then(|(l, _)| bytes(img, l + 0x47e, 1)).is_some_and(|b| b[0] != 0) {
        return Some("start");
    }
    if matches!(c.ct.abs(), DEPLOY | HERO) && !cmds.squads.iter().any(|s| s.gid == c.data) {
        if !open_tile(img, overlay, c, tally) {
            return Some("tile");
        }
    }
    (!army.deploy(overlay, c)).then_some("army")
}

/// Removes the deploys of sub-step `m` that the game refuses and returns [sub-step, GlobalID, reason] for each.
pub(super) fn refuse(img: &mut Image, overlay: &Overlay, cmds: &mut Commands, army: &mut Army, m: u32, tally: &mut Tally)
                     -> Vec<(u32, u32, &'static str)> {
    let mut out = Vec::new();
    let mut kept = Vec::with_capacity(cmds.places.len());
    for c in std::mem::take(&mut cmds.places) {
        let why = if c.sub == m { refusal(img, overlay, cmds, army, &c, tally) } else { None };
        let Some(why) = why else {
            kept.push(c);
            continue;
        };
        cmds.log.retain(|l| (l.sub, l.data) != (c.sub, c.data));
        out.push((c.sub, c.data, why));
    }
    cmds.places = kept;
    out
}

fn slot_units(img: &Image, slots: &[Slot]) -> Vec<(u32, i32, i32)> {
    slots.iter().filter(|s| s.count > 0).filter_map(|s| Some((def_gid(img, s.data as Ptr & ADDR_MASK)?, s.level, s.count))).collect()
}

fn housing(overlay: &Overlay, gid: u32, lvl: i32) -> i32 {
    overlay.data.get(&gid).and_then(|r| r.get(&DATA_HOUSING))
        .and_then(|v| v.get(lvl.max(0) as usize).or(v.last())).map_or(0, |v| *v as i32)
}
