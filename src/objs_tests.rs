use super::*;
use std::collections::BTreeMap;

fn obj(pool: u8, len: usize) -> Obj {
    Obj { pool, bytes: vec![pool; len] }
}

/// Random inserts, removals and lookups against an ordered map, several objects to a page and pages to an object.
#[test]
fn matches_an_ordered_map() {
    let (mut ours, mut map) = (Objs::default(), BTreeMap::new());
    let mut x = 1u64;
    let mut draw = |n: u64| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) % n
    };
    for step in 0..4000u64 {
        let k = 0x5e00_0000_0000 + 0x300 * draw(400);
        if draw(3) == 0 {
            assert_eq!(ours.remove(&k).map(|o| o.bytes), map.remove(&k).map(|o: Obj| o.bytes));
        } else {
            let free = map.range(k + 1..).next().map_or(u64::MAX, |(n, _)| n - k);
            let len = [0x40, 0x300, 0x2000][draw(3) as usize].min(free) as usize;
            let clear = map.range(..k).next_back().is_none_or(|(b, o)| b + o.bytes.len() as u64 <= k);
            if clear {
                ours.insert(k, obj(step as u8, len));
                map.insert(k, obj(step as u8, len));
            }
        }
        let a = 0x5e00_0000_0000 + draw(0x300 * 420);
        let below = map.range(..=a).next_back();
        assert_eq!(ours.before(a), below.map(|w| *w.0), "{a:#x}");
        let want = below.filter(|(b, o)| a - *b < o.bytes.len() as u64);
        assert_eq!(ours.holding(a).map(|h| h.0), want.map(|w| *w.0), "{a:#x}");
        assert_eq!(ours.contains_key(&k), map.contains_key(&k));
        let line = a & !63;
        assert_eq!(ours.touches(line, 64), (line..line + 64).any(|a| ours.holding(a).is_some()), "{line:#x}");
    }
    for p in [3, 200] {
        assert!(ours.of_pool(p).map(|(k, _)| k).eq(map.iter().filter(|(_, o)| o.pool == p).map(|(k, _)| k)));
    }
    assert!(ours.of_pools(&[1, 9]).map(|(k, _)| k).eq(map.iter().filter(|(_, o)| matches!(o.pool, 1 | 9)).map(|(k, _)| k)));
    assert!(ours.keys().eq(map.keys()));
    assert!(ours.values().map(|o| &o.bytes).eq(map.values().map(|o| &o.bytes)));
}

#[test]
fn a_copy_keeps_its_own_objects() {
    let mut a = Objs::default();
    a.extend([(0x1000, obj(1, 8)), (0x2000, obj(2, 8))]);
    let b = a.clone();
    a.get_mut(&0x1000).unwrap().bytes[0] = 9;
    a.remove(&0x2000);
    assert_eq!((b[&0x1000].bytes[0], b.contains_key(&0x2000)), (1, true));
    assert_eq!((a[&0x1000].bytes[0], a.contains_key(&0x2000)), (9, false));
}
