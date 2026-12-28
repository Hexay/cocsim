//! Tests the order of births and deaths within a sub-step.
use super::env::BattleEnv;
use super::stage::by_cast;
use super::kill_order::{Deaths, in_kill_order};
use super::pass::{Step, hitpoint_order};
use super::pass_order::order;
use super::pass_hp::{hitpoint_list, run_hitpoints};
use super::tally::Tally;
use crate::check_spawning::Kid;
use crate::image::{Image, Obj};
use crate::hit::HitCalls;
use crate::hit_spell::{After, HitCast, HitSpellCalls};
use crate::mem::missing;
use crate::memory::{Memory, Overlay};
use crate::step::DEF_SIEGE;
use crate::writes::Writes;

fn kid(gid: u32) -> (u64, Kid) {
    (1, Kid { data: 0, gid, lvl: 0, team: 0, at: (0, 0), leap: None, wait: None, listed: None, hold: false, given: None,
              avatar: false, life: None, master: None, face: None, inherit: None, abilities_from: [None; 2], crew: None })
}

fn cast() -> HitCast {
    HitCast { data: 0, level: 0, lvl: 0, w28: 0, w2c: 0, x: 0, y: 0, words: Vec::new(), after: After::Tick }
}

/// Spell summons and ability releases are both added at once, so ids follow the order in which their owners are
/// reached.
#[test]
fn a_release_after_a_cast_is_born_after_it() {
    let (img, overlay) = (Image::default(), Overlay::default());
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    env.hit_casts = Some(Vec::new());
    env.spawns.push(kid(1));
    env.cast_hit_spell(cast()).unwrap();
    let stopped = env.attempt(|e| {
        e.cast_hit_spell(cast())?;
        missing::<()>("input")
    });
    assert!(stopped.is_err());
    env.cast_hit_spell(cast()).unwrap();
    env.spawns.extend([kid(2), kid(3)]);
    assert_eq!(env.cast_after.len(), 2, "a stopped cast leaves no mark");
    let gids = |v: Vec<(u64, Kid)>| v.into_iter().map(|k| k.1.gid).collect::<Vec<_>>();
    let (first, rest) = by_cast(std::mem::take(&mut env.spawns), &env.cast_after);
    assert_eq!(gids(first), [1]);
    assert_eq!(rest.into_iter().map(gids).collect::<Vec<_>>(), [vec![], vec![2, 3]]);
}

const LEVEL: u64 = 0x10_0000;

fn hp_of(ch: u64) -> u64 {
    ch + 0x8000
}

fn put(img: &mut Image, a: u64, n: u64, v: u64) {
    (0..n).for_each(|i| assert!(img.poke(a + i, (v >> (8 * i)) as u8)));
}

/// A level in battle (state 2) and `units` (GlobalID, address), each with a hitpoint component.
fn image_of(units: &[(u32, u64)]) -> Image {
    let mut img = Image::default();
    img.objs.insert(LEVEL, Obj { pool: 255, bytes: vec![0; 0x800] });
    put(&mut img, LEVEL + 0x58, 8, LEVEL + 0x700);
    put(&mut img, LEVEL + 0x700, 4, 2);
    for &(gid, ch) in units {
        for (at, pool, owner) in [(ch, 0, LEVEL), (hp_of(ch), 13, ch)] {
            img.objs.insert(at, Obj { pool, bytes: vec![0; 0x800] });
            put(&mut img, at + 8, 8, owner);
        }
        put(&mut img, ch + 0x30, 4, gid as u64);
        put(&mut img, ch + 0x34, 4, 1 << 2);
        put(&mut img, ch + 0x48, 8, hp_of(ch));
    }
    img
}

/// Hitpoint components update in creation order, and poison can kill during the update.
#[test]
fn poison_kills_in_creation_order() {
    let units = [(20, 0x20_0000), (19, 0x21_0000), (21, 0x22_0000)];
    const DATA: u64 = 0x30_0000;
    const DATA_GID: u32 = 4_000_074;
    let mut img = image_of(&units);
    let mut head = vec![0; 0x40];
    head[0x18..0x1c].copy_from_slice(&DATA_GID.to_le_bytes());
    img.defs.insert(DATA, head);
    let mut overlay = Overlay::default();
    overlay.bdata.insert(DATA_GID, (0..0x500).chain([DEF_SIEGE]).map(|off| (off, 0)).collect());
    for (_, ch) in units {
        put(&mut img, ch + 0x18, 8, DATA);
        for (off, v) in [(0x1c, 100), (0x20, 100), (0x5c, 1000), (0x60, 640), (0x64, 100_000)] {
            put(&mut img, hp_of(ch) + off, 4, v);
        }
    }
    let s = Step { tick: 0, img_t: &img, t1: &img, overlay: &overlay };
    let mut list = hitpoint_list(&img);
    hitpoint_order(&img, &mut list);
    let (mut now, mut tally, mut deaths) = (img.clone(), Tally::default(), Deaths::default());
    run_hitpoints(&s, &mut now, &list, &mut tally, &mut Writes::default(), (&mut Vec::new(), &mut deaths));
    assert_eq!(deaths.kills, [0x21_0000, 0x20_0000, 0x22_0000], "{:?}", tally.ticks);
}

/// A dying unit's spell takes effect before the next component updates.
#[test]
fn a_cast_kills_where_it_was_cast() {
    let units: Vec<(u32, u64)> = (0..2).map(|i| (19 + i, 0x20_0000 + 0x1_0000 * i as u64)).collect();
    let img = image_of(&units);
    let overlay = Overlay::default();
    let mut deaths = Deaths::default();
    for (_, ch) in &units {
        let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
        env.hit_casts = Some(Vec::new());
        env.death(hp_of(*ch)).unwrap();
        env.cast_hit_spell(cast()).unwrap();
        deaths.take(&mut env);
    }
    let mut victim = 100;
    let order = deaths.in_order(|_, kills| {
        kills.push(victim);
        victim += 1;
    });
    assert_eq!(order, [units[0].1, 100, units[1].1, 101]);
}

/// A death spawn is added at the moment of death, so the unit killed first has the child with the lower id.
#[test]
fn children_are_born_in_the_order_their_parents_died() {
    let units: Vec<(u32, u64)> = (0..4).map(|i| (19 + i, 0x20_0000 + 0x1_0000 * i as u64)).collect();
    let img = image_of(&units);
    let overlay = Overlay::default();
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    env.death(hp_of(units[1].1)).unwrap();
    let stopped = env.attempt(|e| {
        e.death(hp_of(units[2].1))?;
        missing::<()>("input")
    });
    assert!(stopped.is_err());
    env.death(hp_of(units[0].1)).unwrap();
    let order: Vec<u32> = in_kill_order(&units, &env.kills).into_iter().map(|p| p.0).collect();
    assert_eq!(order, [20, 19, 21, 22], "a stopped hit killed nobody");
}

/// A hidden Tesla updates at its own place in the order until revealed, and after every other building once revealed.
#[test]
fn teslas_tick_in_place_in_a_regular_battle() {
    let teslas_of = |match_type: u64| {
        let mut img = Image::default();
        img.objs.insert(LEVEL, Obj { pool: 28, bytes: vec![0; 0x800] });
        img.objs.insert(LEVEL + 0x1000, Obj { pool: 33, bytes: vec![0; 0x100] });
        put(&mut img, LEVEL + 0x270, 4, match_type);
        for (i, data) in [1_000_008u32, 1_000_019, 1_000_009].into_iter().enumerate() {
            let (b, combat, head) = (0x20_0000 + i as u64 * 0x1000, 0x30_0000 + i as u64 * 0x1000, 0x40_0000 + i as u64 * 0x1000);
            img.objs.insert(b, Obj { pool: 3, bytes: vec![0; 0x200] });
            img.objs.insert(combat, Obj { pool: 17, bytes: vec![0; 0x500] });
            let mut bytes = vec![0; 0x20];
            bytes[0x18..0x1c].copy_from_slice(&data.to_le_bytes());
            img.defs.insert(head, bytes);
            for (at, n, v) in [(b + 0x18, 8, head), (b + 0x30, 4, i as u64), (b + 0x34, 4, 2), (b + 0x40, 8, combat), (combat + 8, 8, b)] {
                put(&mut img, at, n, v);
            }
        }
        order(&img).iter().map(|e| e.gid).collect::<Vec<_>>()
    };
    assert_eq!(teslas_of(1), [0, 1, 2]);
    assert_eq!((teslas_of(5), teslas_of(15)), (vec![0, 2, 1], vec![0, 2, 1]));
}
