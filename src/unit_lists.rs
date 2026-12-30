//! The lists the passes walk (run/pass_order.rs, run/clocks.rs, run/pass_hp.rs, run/sub.rs), kept with the image until an
//! object they hold joins or leaves, or a word they were read from is stored (data_names.rs `read_from`).
use super::bytes::Bytes;
use super::defs::Defs;
use super::fast_hash::FastMap;
use super::layout::Size;
use super::mem::Ptr;
use super::memory::DataCtx;
use super::objs::Objs;
use super::subtick::Weapon;
use std::sync::{Arc, OnceLock};

/// (component, owner, pool of the owner, its GlobalID)
pub type Row = (Ptr, Ptr, u8, u32);

#[derive(Default)]
pub struct UnitLists {
    /// combat component list 1
    pub order: OnceLock<Vec<Row>>,
    /// the hitpoint components by their owner's address
    pub hitpoints: OnceLock<Vec<Row>>,
    /// the buildings, the characters and the characters with a movement component, by GlobalID
    pub buildings: OnceLock<Vec<Row>>,
    pub chars: OnceLock<Vec<Row>>,
    pub movers: OnceLock<Vec<Row>>,
    /// the abilities of each owner
    pub abilities: OnceLock<Arc<FastMap<Ptr, Vec<Ptr>>>>,
    /// the weapon data context of each combat component in `order` (memory.rs `data_ctx`)
    pub contexts: OnceLock<FastMap<Ptr, (DataCtx, Option<Weapon>)>>,
    /// ability component → its AbilityList record and every property its abilities have, active or not
    pub properties: OnceLock<FastMap<Ptr, (Bytes, u128)>>,
    /// the size of each building type, by its data address
    pub sizes: OnceLock<FastMap<Ptr, Size>>,
    /// the buildings that may hold guardians
    pub guarded: OnceLock<Vec<Ptr>>,
    of: [Arc<Vec<Ptr>>; POOLS.len()],
    direct: u64,
    stamp: u64,
    defs: Defs,
}

/// Units, buildings and traps, their combat, hitpoint and movement components, and abilities.
const POOLS: [u8; 9] = [0, 2, 3, 12, 17, 13, 18, 14, 38];

impl UnitLists {
    pub fn new(objs: &Objs, defs: &Defs) -> Self {
        UnitLists { of: POOLS.map(|p| objs.pool(p)), direct: objs.direct(), stamp: objs.stamp(), defs: defs.clone(), ..Default::default() }
    }

    pub fn fits(&self, objs: &Objs, defs: &Defs) -> bool {
        // a guardian's place in `order` follows words `read_from` does not name
        let plain = self.guarded.get().is_none_or(Vec::is_empty) || self.stamp == objs.stamp();
        plain && self.direct == objs.direct() && self.defs.same(defs)
            && self.of.iter().zip(POOLS).all(|(v, p)| objs.pool_is(p, v))
    }
}
