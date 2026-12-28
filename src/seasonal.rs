//! Crafting Station abilities, the seasonal defense. The current type's abilities are active and may create extra
//! abilities.
use super::ability_arrow::ArrowCalls;
use super::ability_boost::updates;
use super::ability_update::update;
use super::mem::{Mem, Ptr, R};
use super::modifier_ctor::{NewAbility, ability_ctor, priority};
use super::object::modifier_lookup;

/// Creates an ability and inserts it into `order`, ahead of the first one with lower priority.
pub fn create(c: &mut impl Mem, n: &NewAbility, owner: Ptr, mods: Ptr, order: &mut Vec<Ptr>,
              heap: &impl Fn(Ptr) -> R<u64>) -> R<()> {
    ability_ctor(c, n, owner, mods, heap)?;
    let p = priority(c, n.data)?;
    let mut at = order.len();
    for (i, &o) in order.iter().enumerate() {
        let d = c.ptr(o, 0x10, "ability+0x10 level data")?;
        if priority(c, d)? < p {
            at = i;
            break;
        }
    }
    order.insert(at, n.at);
    Ok(())
}

/// Sets or clears the game system's flag on an ability, then updates it.
pub fn game_flag(c: &mut impl ArrowCalls, ab: Ptr, on: bool) -> R<()> {
    c.write(ab + 0xd3, 1, on as u64, "ability+0xd3 game system")?;
    update(c, ab)
}

/// Updates every ability of `owner`, after their clocks have advanced.
pub fn updates_of(c: &mut impl ArrowCalls, owner: Ptr) -> R<()> {
    let comp = modifier_lookup(c, owner)?;
    if comp == 0 {
        return Ok(());
    }
    for ab in c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")? {
        if ab != 0 && updates(c, ab)? {
            update(c, ab)?;
        }
    }
    Ok(())
}
