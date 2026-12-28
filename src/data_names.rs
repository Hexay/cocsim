//! Which data the addresses in an image's objects name (memory.rs `combat_data`, preferences.rs `pref_objects`),
//! kept with the image until a word they were read from may have changed.
use super::defs::Defs;
use super::fast_hash::FastSet;
use super::mem::{ADDR_MASK, Ptr};
use super::objs::Objs;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

#[derive(Default)]
pub struct Names {
    /// each combat component's AttackerItemData: → (owner or weapon GlobalID, level index)
    pub datas: OnceLock<BTreeMap<Ptr, (u32, usize)>>,
    /// PreferredTarget and class data: → GlobalID
    pub prefs: OnceLock<BTreeMap<Ptr, u32>>,
    /// combat component list 1 (run/pass.rs `order`): (combat, owner, pool, GlobalID)
    pub order: OnceLock<Vec<(Ptr, Ptr, u8, u32)>>,
    /// the buildings by GlobalID (run/clocks.rs)
    pub buildings: OnceLock<Vec<(Ptr, u32)>>,
    /// the state they were read from: `Objs::stamp` and the heads
    pub(super) stamp: u64,
    pub(super) defs: Defs,
}

/// A character or building with hitpoints, as the candidate lists take it (gather_lists.rs `emulated_team`).
pub struct Member {
    pub obj: Ptr,
    pub team: i32,
}

/// The members in the lists' order: buildings by hitpoint component, then characters by GlobalID; with the sets and
/// `Objs::direct` they were read from.
pub struct Roster {
    pub members: Vec<Member>,
    pub walls: FastSet<Ptr>,
    of: [Arc<Vec<Ptr>>; 2],
    direct: u64,
}

const CHARACTER: u8 = 0;
const BUILDING: u8 = 3;

impl Roster {
    pub fn fits(&self, objs: &Objs) -> bool {
        self.direct == objs.direct() && Arc::ptr_eq(&self.of[0], &objs.pool(CHARACTER)) && Arc::ptr_eq(&self.of[1], &objs.pool(BUILDING))
    }

    /// None: a member's component is not in the image.
    pub fn read(objs: &Objs, walls: FastSet<Ptr>) -> Option<Roster> {
        let mut v: Vec<((bool, u64), Member)> = Vec::new();
        for (&obj, o) in objs.of_pools(&[CHARACTER, BUILDING]) {
            let hp = u64::from_le_bytes(o.bytes.get(0x48..0x50)?.try_into().unwrap()) & ADDR_MASK;
            if hp == 0 || o.bytes[0x34] & 4 == 0 {
                continue;
            }
            let team = i32::from_le_bytes(objs.get(&hp)?.bytes.get(0x14..0x18)?.try_into().unwrap());
            let gid = u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap());
            let ch = o.pool == CHARACTER;
            v.push(((ch, if ch { gid as u64 } else { hp }), Member { obj, team }));
        }
        v.sort_by_key(|(k, m)| (*k, m.obj));
        Some(Roster { members: v.into_iter().map(|e| e.1).collect(), walls, of: [objs.pool(CHARACTER), objs.pool(BUILDING)], direct: objs.direct() })
    }

    /// Whether `read` looks at byte `off` of an object of `pool`.
    pub fn read_from(pool: u8, off: u64) -> bool {
        match pool {
            CHARACTER | BUILDING => matches!(off, 0x30..0x35 | 0x48..0x50),
            13 | 18 => matches!(off, 0x14..0x18),
            _ => false,
        }
    }
}

/// Whether the names are read from byte `off` of an object of `pool`: data and component pointers, GlobalIDs, levels,
/// and a projectile's shooter and class.
pub fn read_from(pool: u8, off: u64) -> bool {
    match pool {
        0 => matches!(off, 0x18..0x20 | 0x30..0x38 | 0x40..0x50 | 0x58..0x60 | 0x140..0x144),
        1 => matches!(off, 0x18..0x20 | 0x158..0x160 | 0x1d8..0x1e4),
        2 | 3 => matches!(off, 0x18..0x20 | 0x30..0x38 | 0x40..0x50 | 0x158..0x15c),
        13 | 18 => matches!(off, 0x14..0x18),
        12 | 17 => matches!(off, 0x8..0x20 | 0x230..0x23c),
        14 => matches!(off, 0x170..0x178),
        _ => false,
    }
}
