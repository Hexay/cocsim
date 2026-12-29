//! The tile map for the pathfinder, rebuilt from the buildings. Assumed: every word of it is inferred, as listed in
//! `INFERENCE`.
use super::mem::{ADDR_MASK, Mem, Ptr, R};
use super::object::{hitpoint_getter, hp_0_test};
use super::image::{Image, WallCost};
use super::memory::{Memory, Overlay};
use super::step::hash;
use super::target_tests::is_wall;
use super::watch::Watch;
use std::sync::Arc;

/// The state `wall_tile_cost` prices: at load (full HP, not selected), or now at this HP (hitpoint +0x20).
enum Price {
    Load,
    At(i32),
}

/// Path cost of a live wall's tile: 100 when jumped, else a base plus a hashed spread and a part that falls with lost
/// HP and is reduced while the wall is selected.
fn wall_tile_cost(m: &mut impl Mem, b: Ptr, price: Price) -> R<i32> {
    let full_hp = matches!(price, Price::Load);
    if !is_wall(m, b)? || !hp_0_test(m, b)? {
        return Ok(0);
    }
    let hp = hitpoint_getter(m, b)?;
    if hp == 0 {
        return Ok(0);
    }
    if !full_hp && m.i32(b, 0x120, "wall+0x120 jumped")? > 0 {
        return Ok(100);
    }
    let max = m.i32(hp, 0x1c, "hitpoint+0x1c max hp")? / 100;
    let now = match price {
        Price::Load => max,
        Price::At(hp) => hp / 100,
    };
    let selected = !full_hp && m.i32(b, 0x160, "wall+0x160 selected ms")? > 0;
    let base = m.global_i32(0x27c)?;
    let full = 4000 - base;
    let share = if selected { (full * 3) >> 2 } else { full };
    let noise = hash(m, b, 0)? % 256;
    let part = if max != 0 { share.wrapping_mul(now) / max } else { 0 };
    Ok(noise + base + part)
}

/// The wall's cached tile cost. It changes only on load, selection, selection timeout and jump, never on damage.
/// Assumed: without `stepped`, a selection uses the HP at the start and a timeout the HP at the end.
fn cached_cost(m: &mut impl Mem, b: Ptr, seen: Option<WallCost>, stepped: bool, laid: Option<i32>) -> R<WallCost> {
    let selected = m.i32(b, 0x160, "wall+0x160 selected ms")? > 0;
    let jumped = m.i32(b, 0x120, "wall+0x120 jumped")? > 0;
    let hp = match hitpoint_getter(m, b)? {
        0 => 0,
        p => m.i32(p, 0x20, "hitpoint+0x20 hp")?,
    };
    let cost = match (laid, seen) {
        (Some(cost), _) => cost,
        (_, Some(c)) if (c.selected, c.jumped) == (selected, jumped) => c.cost,
        (_, None) if !selected && !jumped => wall_tile_cost(m, b, Price::Load)?,
        (_, Some(c)) if stepped && selected && !c.selected => wall_tile_cost(m, b, Price::At(c.hp))?,
        _ => wall_tile_cost(m, b, Price::At(hp))?,
    };
    Ok(WallCost { selected, jumped, hp, cost })
}

/// Steps the wall costs `img` holds to its state, once per sub-step.
pub fn follow_walls(img: &mut Image, overlay: &Overlay) {
    let blds = img.objs.pool(3);
    if img.wall_watch.as_ref().is_some_and(|(of, _)| Arc::ptr_eq(of, &blds)) {
        return follow_written(img, overlay);
    }
    let laid = img.repriced.take();
    let mut held = std::mem::take(&mut img.wall_costs);
    let costs = Arc::make_mut(&mut held);
    let mut whole = true;
    costs.retain(|b, _| img.objs.contains_key(b));
    let mut m = Memory::new(img, overlay, None);
    for &b in blds.iter() {
        let seen = match costs.get(&b) {
            Some(None) => continue,
            Some(c) => *c,
            None => match is_wall(&mut m, b) {
                Ok(true) => None,
                Ok(false) => {
                    costs.insert(b, None);
                    continue;
                }
                Err(_) => {
                    whole = false;
                    continue;
                }
            },
        };
        match cached_cost(&mut m, b, seen, true, laid.get(&b).copied()) {
            Ok(c) => {
                costs.insert(b, Some(c));
            }
            Err(_) => whole = false,
        }
    }
    let pairs = costs.iter().filter(|(_, c)| c.is_some()).map(|(&b, _)| (b, hp_of(img, b))).collect();
    img.wall_watch = whole.then(|| (blds, Watch::new(&img.objs, pairs)));
    img.wall_costs = held;
}

fn hp_of(img: &Image, b: Ptr) -> Ptr {
    u64::from_le_bytes(img.objs[&b].bytes[0x48..0x50].try_into().unwrap()) & ADDR_MASK
}

/// `follow_walls` on the walls written since the last one: the cost of another stands.
fn follow_written(img: &mut Image, overlay: &Overlay) {
    let Some((of, mut watch)) = img.wall_watch.take() else { return };
    let laid = img.repriced.take();
    for (i, b) in watch.changed(&img.objs) {
        let seen = img.wall_costs.get(&b).copied().flatten();
        let now = cached_cost(&mut Memory::new(img, overlay, None), b, seen, true, laid.get(&b).copied());
        // most were written elsewhere (the clocks of their hitpoints)
        if let Some(c) = now.ok().filter(|c| Some(*c) != seen) {
            Arc::make_mut(&mut img.wall_costs).insert(b, Some(c));
        }
        watch.rebind(i, hp_of(img, b));
    }
    img.wall_watch = Some((of, watch));
}

#[cfg(test)]
mod tests {
    use super::super::image::Obj;
    use super::super::mem::DEF_CLASS_71;
    use super::*;

    const WALL: Ptr = 0x1000;
    const HP: Ptr = 0x2000;
    const DATA: Ptr = 0x3000;
    const GID: u32 = 1_000_010;

    fn set(img: &mut Image, a: Ptr, v: i32) {
        v.to_le_bytes().iter().enumerate().for_each(|(i, b)| assert!(img.poke(a + i as u64, *b)));
    }

    /// A 1000 HP wall (base 1000, no noise) followed once at load.
    fn loaded() -> (Image, Overlay) {
        let mut img = Image::default();
        img.objs.insert(WALL, Obj { pool: 3, bytes: vec![0; 0x200] });
        img.objs.insert(HP, Obj { pool: 18, bytes: vec![0; 0x40] });
        let mut head = vec![0; 0x40];
        head[0x18..0x1c].copy_from_slice(&GID.to_le_bytes());
        img.defs.insert(DATA, head);
        for (a, v) in [(WALL + 0x18, DATA as i32), (WALL + 0x34, 4), (WALL + 0x48, HP as i32), (HP + 0x1c, 100_000),
                       (HP + 0x20, 100_000)] {
            set(&mut img, a, v);
        }
        let mut o = Overlay::default();
        o.globals.insert(0x27c, 1000);
        o.bdata.entry(GID).or_default().insert(DEF_CLASS_71, 1);
        follow_walls(&mut img, &o);
        (img, o)
    }

    fn cost(img: &Image) -> i32 {
        img.wall_costs[&WALL].unwrap().cost
    }

    #[test]
    fn wall_cost_follows_its_own_image() {
        let (mut dump, o) = loaded();
        let full = cost(&dump);
        set(&mut dump, HP + 0x20, 50_000);
        follow_walls(&mut dump, &o);
        assert_eq!(cost(&dump), full, "no re-price on damage");

        let mut window = dump.clone();
        set(&mut window, WALL + 0x160, 4000);
        set(&mut window, HP + 0x20, 20_000);
        follow_walls(&mut window, &o);
        assert_eq!(full - cost(&window), 3000 - 2250 / 2, "first selection: × 3/4 at the HP the sub-step started with");
        assert_eq!(cost(&dump), full, "the window's copy is its own");

        set(&mut window, HP + 0x20, 10_000);
        set(&mut window, WALL + 0x160, 0);
        let mut ran = window.clone();
        follow_walls(&mut window, &o);
        assert_eq!(full - cost(&window), 3000 - 300, "a timer's end follows the sub-step's hits");
        ran.repriced.borrow_mut().insert(WALL, 777);
        follow_walls(&mut ran, &o);
        assert_eq!(cost(&ran), 777, "the simulator's own re-price stands");
        set(&mut ran, HP + 0x20, 5_000);
        follow_walls(&mut ran, &o);
        assert_eq!(cost(&ran), 777);
        set(&mut window, WALL + 0x120, 64);
        follow_walls(&mut window, &o);
        assert_eq!(cost(&window), 100, "jumped");
    }
}

/// `b`'s tile cost priced now.
pub(super) fn price_now(m: &mut impl Mem, b: Ptr) -> R<i32> {
    let hp = hitpoint_getter(m, b)?;
    let hp = m.i32(hp, 0x20, "hitpoint+0x20 hp")?;
    wall_tile_cost(m, b, Price::At(hp))
}

/// A live wall's tile cost as `m` sees the wall now, `seen` being the cost the image holds.
pub(super) fn live_cost(m: &mut impl Mem, b: Ptr, seen: Option<WallCost>) -> R<i32> {
    Ok(cached_cost(m, b, seen, false, None)?.cost)
}
