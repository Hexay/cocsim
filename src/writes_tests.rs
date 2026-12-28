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
fn a_store_is_near_its_page_at_any_high_bits() {
    let mut w = Writes::default();
    w.store(1 << 62 | 0x5e00_0000_1020, 4, 5);
    assert!(w.near(0x5e00_0000_1ff0) && w.near_high(0x5e00_0000_1ff0) && !w.near(0x5e00_0000_2020));
    w.store(0x5e00_0000_2020, 4, 5);
    assert!(w.near(0x5e00_0000_2020) && !w.near_high(0x5e00_0000_2020));
}
