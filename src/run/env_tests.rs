//! Tests that a later step within a sub-step sees what earlier steps wrote, including the current clock.
use super::env::BattleEnv;
use super::env_slow::apply_slows;
use super::spawn::newborn_substep;
use super::ticks::newborn_ticks;
use super::tally::Tally;
use crate::ability_dash::dash;
use crate::ability_update::update;
use crate::area_hit::AreaCalls;
use crate::image::{Image, Obj};
use crate::combat_tick::dt_gate;
use crate::hit::HitCalls;
use crate::astar::PathOut;
use crate::char_ctor::CHAR_LEVEL;
use crate::mem::{Mem, Ptr};
use crate::mover::{clear_path, path_clear};
use crate::memory::{Memory, Overlay};
use crate::proximity::proximity_tick;

const UNIT: Ptr = 0x10_0000;
const COMBAT: Ptr = 0x11_0000;
const LEVEL: Ptr = 0x12_0000;
const ABILITY: Ptr = 0x13_0000;
const ROW: Ptr = 0x14_0000;
const DATA: Ptr = 0x15_0000;
const ROW_GID: u32 = 77_000_001;

fn put(img: &mut Image, a: Ptr, n: u64, v: u64) {
    (0..n).for_each(|i| assert!(img.poke(a + i, (v >> (8 * i)) as u8)));
}

/// A character with a combat, whose active ability gives 100 % damage and 50 % attack speed (property 0x2c).
fn image(sub_step: u64) -> Image {
    let mut img = Image::default();
    for (a, pool) in [(UNIT, 0), (COMBAT, 12), (LEVEL, 255), (ABILITY, 38), (ROW, 255), (DATA, 255)] {
        img.objs.insert(a, Obj { pool, bytes: vec![0; 0x800] });
    }
    let mut head = vec![0; 0x40];
    head[0x18..0x1c].copy_from_slice(&ROW_GID.to_le_bytes());
    img.defs.insert(ROW, head);
    for (a, v) in [(UNIT + 8, LEVEL), (UNIT + 0x40, COMBAT), (ABILITY + 0x10, ROW), (ABILITY + 0x18, DATA),
                   (ABILITY + 0x38, UNIT), (ABILITY + 0x40, COMBAT), (DATA + 0xe0, 1 << 0x2c)] {
        put(&mut img, a, 8, v);
    }
    put(&mut img, ABILITY + 0xca, 1, 1);
    put(&mut img, DATA + 0x84, 4, 100);
    put(&mut img, DATA + 0x88, 4, 50);
    put(&mut img, LEVEL + 0x60, 4, sub_step);
    img
}

/// A slow takes effect at once, so a freeze applied in this sub-step holds a Spiky Tower's wind before the sub-step
/// ends.
#[test]
fn a_slow_acts_in_the_stage_that_adds_it() {
    let (mut img, overlay) = (image(0), Overlay::default());
    let slows = {
        let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
        env.births = true;
        assert_eq!(dt_gate(&mut env, UNIT, 16).unwrap(), 16);
        env.slow_add(UNIT, 30, 10, 0).unwrap();
        assert_eq!(dt_gate(&mut env, UNIT, 16).unwrap(), 11);
        env.slow_add(UNIT, 100, 10, 1).unwrap();
        assert_eq!(dt_gate(&mut env, UNIT, 16).unwrap(), 11, "a delayed entry waits");
        env.slow_add(UNIT, 100, 10, 0).unwrap();
        assert_eq!(dt_gate(&mut env, UNIT, 16).unwrap(), 0);
        std::mem::take(&mut env.slows)
    };
    apply_slows(&mut img, slows);
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    assert_eq!(dt_gate(&mut env, UNIT, 16).unwrap(), 0, "the next stage reads the same list");
}

/// Starting a dash removes the dasher's slows.
#[test]
fn a_dash_ends_the_slow_on_its_unit() {
    const MOV: Ptr = 0x16_0000;
    let (mut img, overlay) = (image(0), Overlay::default());
    img.objs.insert(MOV, Obj { pool: 14, bytes: vec![0; 0x800] });
    put(&mut img, UNIT + 0x58, 8, MOV);
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    env.births = true;
    env.slow_add(UNIT, 30, 10, 0).unwrap();
    assert_eq!(dt_gate(&mut env, UNIT, 16).unwrap(), 11);
    let stop = dash(&mut env, ABILITY).unwrap_err();
    assert!(stop.0.contains("not dashing"), "past the clear, on the bare unit: {}", stop.0);
    assert_eq!(dt_gate(&mut env, UNIT, 16).unwrap(), 16);
}

/// A hero revived mid-step is already among a defence's candidates later in that step.
#[test]
fn a_hero_revived_before_the_pass_is_on_the_candidate_list() {
    const HERO: Ptr = 0x20_0000;
    const HERO_HP: Ptr = 0x21_0000;
    const UNIT_HP: Ptr = 0x22_0000;
    let (mut img, overlay) = (image(0), Overlay::default());
    img.objs.insert(HERO, Obj { pool: 0, bytes: vec![0; 0x800] });
    for (o, hp, team) in [(UNIT, UNIT_HP, 1), (HERO, HERO_HP, 0)] {
        img.objs.insert(hp, Obj { pool: 13, bytes: vec![0; 0x200] });
        put(&mut img, o + 0x48, 8, hp);
        put(&mut img, o + 0x34, 1, 1 << 2);
        put(&mut img, hp + 0x14, 4, team);
    }
    put(&mut img, COMBAT + 8, 8, UNIT);
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    env.hp_t = Some(&img);
    assert!(env.live_team(COMBAT, false).unwrap().is_empty());
    env.set_hp_i32(HERO_HP, 0x20, 1_350_000, "hp").unwrap();
    assert_eq!(env.live_team(COMBAT, false).unwrap(), [HERO]);
    env.set_hp_i32(HERO_HP, 0x20, 0, "hp").unwrap();
    assert!(env.live_team(COMBAT, false).unwrap().is_empty());
}

/// The alone state +0xd8 of a unit `age` logic steps old whose ability clock stood still for 1296 sub-steps.
fn alone_state(age: u64) -> i32 {
    const COMP: Ptr = 0x20_0000;
    let (mut img, mut overlay) = (image(6128), Overlay::default());
    img.objs.insert(COMP, Obj { pool: 255, bytes: vec![0; 0x800] });
    for (a, v) in [(COMP + 0x18, COMP + 0x400), (COMP + 0x400, ABILITY), (UNIT + 0xd0, COMP), (LEVEL + 0x58, LEVEL + 0x700)] {
        put(&mut img, a, 8, v);
    }
    for (a, v) in [(COMP + 0x24, 1), (UNIT + 0x30, 501_000_010), (UNIT + 0x134, 64 * age), (LEVEL + 0x700, 2),
                   (ABILITY + 0x144, 0x10_0000), (ABILITY + 0xf0, 73_280)] {
        put(&mut img, a, 4, v);
    }
    put(&mut img, UNIT + 0x36, 1, 1 << 3);
    overlay.data.insert(ROW_GID, [0x1f8, 0x200].into_iter().map(|off| (off, vec![600])).collect());
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    env.hatch_births = true;
    proximity_tick(&mut env, UNIT).unwrap();
    env.i32(ABILITY, 0xd8, "proximity").unwrap()
}

/// A unit held in a portal does not advance its ability clocks.
#[test]
fn the_proximity_test_counts_the_time_in_a_portal() {
    assert_eq!([1467, 1468, 1469, 1470].map(alone_state), [0, 0, 1, 0]);
}

/// A Magic Mirror copy of the Archer Queen gets its health override in the sub-step it is born.
#[test]
fn a_newborns_health_override_sets_its_hp() {
    const COMP: Ptr = 0x20_0000;
    const HP: Ptr = 0x21_0000;
    let (mut img, mut overlay) = (image(5741), Overlay::default());
    img.objs.insert(COMP, Obj { pool: 255, bytes: vec![0; 0x800] });
    img.objs.insert(HP, Obj { pool: 13, bytes: vec![0; 0x200] });
    let mut queen = vec![0; 0x40];
    queen[0x18..0x1c].copy_from_slice(&28_000_001u32.to_le_bytes());
    img.defs.insert(COMP + 0x10_0000, queen);
    for (a, v) in [(COMP + 0x18, COMP + 0x400), (COMP + 0x400, ABILITY), (UNIT + 0xd0, COMP), (UNIT + 0x48, HP),
                   (UNIT + 0x18, COMP + 0x10_0000), (UNIT + 0x40, 0), (ABILITY + 0x40, 0), (ABILITY + 0x48, HP), (HP + 8, UNIT), (DATA + 0xe0, 1 << 0x3e)] {
        put(&mut img, a, 8, v);
    }
    for (a, v) in [(COMP + 0x24, 1), (HP + 0x18, 522_200), (HP + 0x1c, 522_200), (HP + 0x20, 522_200), (DATA + 0xd4, 321_600)] {
        put(&mut img, a, 4, v);
    }
    put(&mut img, UNIT + 0x34, 4, 1 << 19 | 1 << 2);
    put(&mut img, ABILITY + 0xca, 1, 0);
    overlay.data.insert(ROW_GID, (0..0x500).map(|off| (off, vec![0])).collect());
    let mut tally = Tally::default();
    newborn_substep(&mut img, &overlay, &[UNIT], &mut tally);
    let word = |a: Ptr| (0..4).rev().fold(0, |v, i| v << 8 | img.byte(a + i).unwrap() as u32);
    assert_eq!((word(HP + 0x1c), word(HP + 0x20)), (321_600, 321_600), "{:?}", tally.ticks);
}

/// A snake let out by a building's death blast ages and uses up deploy delay in its birth step.
#[test]
fn a_character_born_of_a_buildings_tick_ticks_in_the_same_step() {
    const HP: Ptr = 0x21_0000;
    let (mut img, mut overlay) = (image(2788), Overlay::default());
    img.objs.insert(HP, Obj { pool: 13, bytes: vec![0; 0x200] });
    put(&mut img, UNIT + 0x48, 8, HP);
    put(&mut img, UNIT + 0x18, 8, ROW);
    overlay.data.insert(ROW_GID, (0..0x500).map(|off| (CHAR_LEVEL + off, vec![0])).collect());
    overlay.bdata.insert(ROW_GID, (0..0x500).map(|off| (off, 0)).collect());
    for (a, v) in [(UNIT + 0x34, 1 << 2), (UNIT + 0x144, 200), (HP + 0x20, 50_000)] {
        put(&mut img, a, 4, v);
    }
    put(&mut img, UNIT + 0x18d, 1, 1);
    let mut tally = Tally::default();
    newborn_ticks(&mut img, &overlay, &[UNIT], &mut tally);
    let word = |a: Ptr| (0..4).rev().fold(0, |v, i| v << 8 | img.byte(a + i).unwrap() as u32);
    assert_eq!((word(UNIT + 0x134), word(UNIT + 0x144)), (64, 136), "{:?}", tally.ticks);
}

/// A path over a wall opened by a Jump Spell is not kept, so re-picking the same target plans a new path.
#[test]
fn a_path_over_a_jumped_wall_is_not_kept() {
    let (mut img, overlay) = (image(9244), Overlay::default());
    for (a, v) in [(UNIT + 0x9c, 1), (UNIT + 0xa0, 400)] {
        put(&mut img, a, 4, v);
    }
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    let out = PathOut { nodes: vec![(15_871, 11_404)], jumped_wall: true, found: true, ..Default::default() };
    env.lay_result(UNIT, out).unwrap();
    assert_eq!(env.u8(UNIT, 0x131, "jumped").unwrap(), 1);
    assert!(!path_clear(&mut env, UNIT).unwrap());
    clear_path(&mut env, UNIT).unwrap();
    assert_eq!(env.u8(UNIT, 0x131, "jumped").unwrap(), 0);
}

/// The combat boost timer an ability update leaves on the unit; `counted`: in 3b or 3c.
fn boost_ticks(sub_step: u64, counted: bool) -> i32 {
    let (img, mut overlay) = (image(sub_step), Overlay::default());
    overlay.data.insert(ROW_GID, [0x130, 0x138].into_iter().map(|off| (off, vec![0])).collect());
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    (env.births, env.frame_counted) = (true, counted);
    update(&mut env, ABILITY).unwrap();
    assert_eq!(env.i32(COMBAT, 0x3e0, "attack speed").unwrap(), 50);
    env.i32(COMBAT, 0x3e4, "boost timer").unwrap()
}

/// A friendly death late in the step extends the Dragon Duke's boost by two logic steps, the same as one during the
/// normal ability update.
#[test]
fn an_update_in_3b_still_runs_in_the_logic_sub_step() {
    assert_eq!((boost_ticks(3, false), boost_ticks(4, true)), (2, 2));
    assert_eq!((boost_ticks(2, false), boost_ticks(4, false)), (1, 1));
}
