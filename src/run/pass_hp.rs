//! Updates every hitpoint component after the combat updates.
use super::env::BattleEnv;
use super::env_hit::{SHADOW, apply_hits};
use super::env_move::lay_paths;
use super::env_shot::add_births;
use super::env_slow::apply_slows;
use super::kill_order::Deaths;
use super::own;
use super::pass::{Entry, Step, copy_bytes};
use super::pass_order::{entries, rows};
use super::tally::Tally;
use crate::check_spawning::Kid;
use crate::image::Image;
use crate::hitpoint::{hitpoint_tick, idle};
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::Memory;
use crate::writes::Writes;

/// Applies hits to hitpoint components, including newborns, which take damage this sub-step although they do not update
/// yet.
pub fn land_hits(img: &mut Image, s: &Step, hps: &[Entry], heap: &Writes) {
    apply_hits(img, s.img_t, hps, heap);
    if std::ptr::eq(s.img_t, s.t1) {
        return;
    }
    let born: Vec<Entry> = hitpoint_list(s.t1).into_iter().filter(|e| !s.img_t.objs.contains_key(&e.owner)).collect();
    apply_hits(img, s.t1, &born, heap);
}

/// Objects with a hitpoint component (+0x48 when +0x34 bit 2); `Entry::combat` holds the component.
pub fn hitpoint_list(img: &Image) -> Vec<Entry> {
    entries(img.units().hitpoints.get_or_init(|| rows(read_hitpoints(img))))
}

fn read_hitpoints(img: &Image) -> Vec<Entry> {
    img.objs.of_pools(&[0, 2, 3]).filter(|(_, o)| o.bytes.len() >= 0x50 && o.bytes[0x34] & 4 != 0)
        .filter_map(|(a, o)| {
            let hp = u64::from_le_bytes(o.bytes[0x48..0x50].try_into().unwrap()) & ADDR_MASK;
            img.objs.contains_key(&hp).then(|| Entry { combat: hp, owner: *a, pool: o.pool,
                                                       gid: u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()) })
        }).collect()
}

const SINCE_HIT: usize = 0x2c;

/// The tick of a component with nothing running (hitpoint.rs `idle`: most walls, every tick); false: not such a one.
fn idle_tick(s: &Step, img: &mut Image, e: &Entry, heap: &Writes) -> bool {
    let (now, old) = (&img.objs, &s.img_t.objs);
    let Some(at) = now.position(e.combat) else { return false };
    let t = if now.moves() == old.moves() { Some(old.nth(at)) } else { old.get(&e.combat) };
    let (hp, Some(t), Some(owner)) = (now.nth(at), t, now.get(&e.owner)) else { return false };
    let (hp, owner) = (&hp.bytes, &owner.bytes);
    let own = hp.get(8..15) == Some(&e.owner.to_le_bytes()[..7]);
    if e.pool == 0 || !own || hp.len() < 0x128 || heap.any_in(e.combat | SHADOW, 0x128) || !idle(hp, &t.bytes, owner) {
        return false;
    }
    let n = i32::from_le_bytes(hp[SINCE_HIT..SINCE_HIT + 4].try_into().unwrap()).wrapping_add(1);
    // neither a wall's price nor an object's phase reads it, and no view does (`Image::stored`)
    img.objs.nth_unwatched(at).bytes[SINCE_HIT..SINCE_HIT + 4].copy_from_slice(&n.to_le_bytes());
    true
}

/// Updates hitpoints in order. Releases and deaths that happen here, such as by poison or decay, go to `out` to be
/// built.
pub fn run_hitpoints(s: &Step, img: &mut Image, list: &[Entry], tally: &mut Tally, heap: &mut Writes,
                     out: (&mut Vec<(Ptr, Kid)>, &mut Deaths)) {
    let (spawns, deaths) = out;
    let owned = own::owned_bytes_of(own::HP_FIELDS);
    let hit_offs = own::owned_bytes_of(own::HIT_FIELDS);
    for e in list {
        if idle_tick(s, img, e, heap) {
            continue;
        }
        let mut env = BattleEnv::new(Memory::new(img, s.overlay, None));
        env.hp_t = Some(s.img_t);
        (env.births, env.frame_counted, env.lands_here) = (true, true, true);
        env.hit_casts = Some(Vec::new());
        if heap.any_in(e.combat | SHADOW, hit_offs[hit_offs.len() - 1] + 1) {
            env.m.writes = hit_offs.iter().map(|o| (e.combat + o) | SHADOW)
                .filter_map(|a| heap.get(a).map(|b| (a, b))).collect();
        }
        let r = hitpoint_tick(&mut env, e.combat);
        let writes = std::mem::take(&mut env.m.writes);
        let (laid, born) = (std::mem::take(&mut env.laid), std::mem::take(&mut env.born));
        let (slows, kids) = (std::mem::take(&mut env.slows), std::mem::take(&mut env.spawns));
        let notes = std::mem::take(&mut env.fallbacks);
        if r.is_ok() {
            deaths.take(&mut env);
        }
        drop(env);
        tally.fallbacks(&notes);
        match r {
            Ok(()) => {
                // A lethal hit can activate an ability that moves the unit, such as a dash.
                lay_paths(img, laid);
                add_births(img, born);
                spawns.extend(kids);
                apply_slows(img, slows);
                for p in writes.patches() {
                    if p.at & SHADOW != 0 {
                        heap.lay(&p);
                    } else {
                        img.lay(&p);
                    }
                }
            }
            Err(m) => {
                tally.tick("hitpoint: missing input");
                tally.abort(&m.0);
                copy_bytes(img, s.t1, e.combat, &owned);
            }
        }
    }
}
