//! Tests of a Clone pulse on a spot no ground unit can stand on.
use super::env::BattleEnv;
use crate::clone_spell::clone_pulse;
use crate::image::{Image, Obj};
use crate::leap::DATA_HOUSING;
use crate::mem::Ptr;
use crate::memory::{Memory, Overlay};
use crate::step::DEF_SIEGE;

const LEVEL: Ptr = 0x10_0000;
const SPELL: Ptr = 0x11_0000;
const WALKER: Ptr = 0x20_0000;
const FLYER: Ptr = 0x30_0000;
const PART: Ptr = 0x1_0000;
const DATA: Ptr = 0x8_0000;
const HOUSING: i64 = 5;
/// Far enough past the map's edge that nothing snaps back onto it.
const OUT: u64 = 40_000;

fn put(img: &mut Image, a: Ptr, n: u64, v: u64) {
    (0..n).for_each(|i| assert!(img.poke(a + i, (v >> (8 * i)) as u8)));
}

fn row(overlay: &mut Overlay, img: &mut Image, at: Ptr, gid: u32, flies: i64) {
    let mut head = vec![0; 0x40];
    head[0x18..0x1c].copy_from_slice(&gid.to_le_bytes());
    img.defs.insert(at, head);
    overlay.data.insert(gid, (0..0x500).chain([DATA_HOUSING]).map(|off| (off, vec![HOUSING])).collect());
    overlay.data.get_mut(&gid).unwrap().insert(0x40c, vec![0]);
    let set = [(0xc8, 1), (0x230, flies), (DEF_SIEGE, 0)];
    overlay.bdata.insert(gid, (0..0x500).map(|off| (off, 0)).chain(set).collect());
}

#[test]
fn a_walker_without_a_spot_leaves_the_pulse_to_the_next_original() {
    let (mut img, mut overlay) = (Image::default(), Overlay::default());
    for (a, pool) in [(LEVEL, 255), (SPELL, 35)] {
        img.objs.insert(a, Obj { pool, bytes: vec![0; 0x800] });
    }
    for (i, unit) in [WALKER, FLYER].into_iter().enumerate() {
        for (a, pool) in [(unit, 0), (unit + PART, 13), (unit + 2 * PART, 14)] {
            img.objs.insert(a, Obj { pool, bytes: vec![0; 0x800] });
        }
        row(&mut overlay, &mut img, unit + DATA, 4_000_001 + i as u32, i as i64);
        for (a, v) in [(unit + 8, LEVEL), (unit + 0x18, unit + DATA), (unit + 0x48, unit + PART), (unit + 0x58, unit + 2 * PART)] {
            put(&mut img, a, 8, v);
        }
        for (a, v) in [(unit + 0x20, OUT), (unit + 0x24, OUT), (unit + 0x30, 501_000_000 + i as u64), (unit + 0x34, 1 << 2 | 1 << 4),
                       (unit + PART + 0x20, 100)] {
            put(&mut img, a, 4, v);
        }
    }
    row(&mut overlay, &mut img, SPELL + DATA, 26_000_016, 0);
    for (a, v) in [(SPELL + 8, LEVEL), (SPELL + 0x18, SPELL + DATA)] {
        put(&mut img, a, 8, v);
    }
    for (a, v) in [(LEVEL + 0x18, 50 << 9), (LEVEL + 0x1c, 50 << 9), (SPELL + 0x20, OUT), (SPELL + 0x24, OUT),
                   (SPELL + 0x134, 1000), (SPELL + 0x1a0, 2 * HOUSING as u64)] {
        put(&mut img, a, 4, v);
    }
    let mut env = BattleEnv::new(Memory::new(&img, &overlay, None));
    let mut originals = Vec::new();
    let copy = clone_pulse(&mut env, SPELL, Some(&mut originals)).unwrap().expect("the flyer needs no spot");
    assert_eq!(originals, [WALKER, FLYER]);
    assert_eq!((copy.data, copy.at, copy.budget), (FLYER + DATA, (OUT as i32, OUT as i32), HOUSING as i32));
}
