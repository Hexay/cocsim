//! Passes a parent's special abilities on to a child that inherits them.
use super::alloc::BirthAlloc;
use super::birth::{ability_list, stage};
use super::grant::{grant, held};
use crate::ability_grant::Grant;
use crate::ability_inherit::{copy_state, inheritable, refresh, same_ability};
use crate::char_ctor::add_component;
use crate::image::Image;
use crate::mem::{Mem, Ptr, R, missing};
use crate::modifier_ctor::MODIFIER;
use crate::memory::Overlay;

const LIST: u64 = 5;
const OWNER_MODIFIER: u64 = 0x38 + 8 * MODIFIER;

/// Gives `child` a copy of the parent's modifier `from`, creating the child's modifier if it has none.
pub(super) fn inherit(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, child: Ptr, from: Ptr) -> R<()> {
    let mut srcs = Vec::new();
    stage(img, overlay, |c| inheritable(c, from).map(|v| srcs = v))?;
    if held(img, child).is_none() {
        let Some(m) = al.word(child + OWNER_MODIFIER) else { return missing("inherited modifier slot (not recorded)") };
        stage(img, overlay, |c| add_component(c, child, m, MODIFIER))?;
        img.synth.insert(child | LIST, ability_list(m, &[]));
    }
    for src in srcs {
        let order = held(img, child).map(|h| h.1).unwrap_or_default();
        let mut twin = None;
        let mut key = (0, 0);
        stage(img, overlay, |c| {
            twin = same_ability(c, &order, src)?;
            let data = c.ptr(src, 0x10, "ability+0x10 level data")?;
            key = (c.i32(data, 0x18, "SpecialAbilityData+0x18 GlobalID")? as u32, c.i32(src, 0x58, "ability+0x58 level")?);
            Ok(())
        })?;
        match twin {
            Some(a) => stage(img, overlay, |c| refresh(c, a, src))?,
            None => {
                let g = Grant { to: child, gid: key.0, lvl: key.1, source: 0, by_spell: false, replace: false };
                let a = grant(img, &g, al, overlay)?;
                stage(img, overlay, |c| copy_state(c, a, src))?;
            }
        }
    }
    Ok(())
}
