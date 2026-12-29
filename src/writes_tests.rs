use super::*;

#[test]
fn covers_words_within_and_across_lines() {
    let mut w = Writes::default();
    w.store(0x103c, 8, 0x1122_3344_5566_7788);
    assert_eq!(w.cover(0x103c, 8), Cover::All(0x1122_3344_5566_7788));
    assert_eq!((w.cover(0x1040, 4), w.cover(0x1040, 8)), (Cover::All(0x1122_3344), Cover::Part));
    assert_eq!((w.cover(0x1030, 8), w.get(0x103c)), (Cover::Nothing, Some(0x88)));
    w.remove(0x103c);
    assert_eq!((w.cover(0x103c, 4), w.iter().count()), (Cover::Part, 7));
}

#[test]
fn nested_recordings_undo_their_own_stores() {
    let mut w = Writes::default();
    w.store(0x1000, 4, 1);
    let outer = w.begin();
    w.store(0x1000, 4, 2);
    let inner = w.begin();
    w.store(0x1000, 4, 3);
    w.store(0x2000, 1, 9);
    w.rollback(inner);
    assert_eq!((w.cover(0x1000, 4), w.get(0x2000), w.near(0x2000)), (Cover::All(2), None, false));
    let kept = w.begin();
    w.store(0x1004, 1, 7);
    w.commit(kept);
    w.store(0x1000, 4, 4);
    let mut bytes = [0; 64];
    (bytes[0], bytes[4]) = (4, 7);
    assert_eq!(w.take_touched(outer), vec![Patch { at: 0x1000, mask: 0b1_0001, bytes }]);
    assert_eq!((w.cover(0x1000, 4), w.get(0x1004)), (Cover::All(1), None));
}

#[test]
fn a_store_is_near_its_line_at_any_high_bits() {
    let mut w = Writes::default();
    w.store(1 << 62 | 0x5e00_0000_1020, 4, 5);
    assert!(w.near(0x5e00_0000_1030) && w.near_high(0x5e00_0000_1030));
    assert!(!w.near(0x5e00_0000_1040) && !w.near_high(0x5e00_0000_1040) && !w.near(0x5e00_0000_2020));
    w.store(0x5e00_0000_2020, 4, 5);
    assert!(w.near(0x5e00_0000_2020) && !w.near_high(0x5e00_0000_2020));
}

#[test]
fn an_aligned_read_agrees_with_cover() {
    let mut w = Writes::default();
    let mut x = 7u64;
    for _ in 0..300 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        w.store(0x5e00_0000_1000 + (x >> 33) % 400, 1 << (x >> 60 & 3), x);
    }
    for n in [1, 4, 8] {
        for a in (0x5e00_0000_0f80..0x5e00_0000_1200).step_by(n) {
            let want = Some(w.cover(a, n)).filter(|c| *c != Cover::Part);
            assert_eq!(w.aligned(a, n), want, "{a:#x} {n}");
        }
    }
    w.store(1 << 62 | 0x5e00_0000_1f00, 4, 5);
    assert_eq!(w.aligned(0x5e00_0000_1f00, 4), None, "the higher store is the caller's to look at");
}

#[test]
fn touches_name_every_line_stored_to() {
    let mut w = Writes::default();
    assert_eq!(w.take_touches(), None);
    w.store(0x1000, 4, 1);
    w.store(1 << 62 | 0x2040, 4, 1);
    assert_eq!(w.take_touches(), Some(vec![line_of(0x1000), line_of(0x2040)]));
    let m = w.begin();
    w.store(0x1000, 4, 2);
    w.store(0x1004, 4, 2);
    w.rollback(m);
    assert_eq!(w.take_touches(), Some(vec![line_of(0x1000)]));
    assert_eq!(w.take_touches(), Some(vec![]));
}
