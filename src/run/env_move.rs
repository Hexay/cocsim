//! Supplies unit movement with its path nodes and with which subtiles can be walked on.
use super::env::BattleEnv;
use super::walls_record::{WALLS, encode};
use crate::image::{Image, Obj};
use crate::mem::{Mem, Ptr, R, missing};
use crate::mover::MoveCalls;

const PATH: u8 = 30;

fn word(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Something a path plan leaves behind: a unit's path (nodes goal first), its wall list, or a radius mark for a
/// hitpoint's listeners.
pub enum Laid {
    Path(Ptr, Vec<(i32, i32)>),
    Walls(Ptr, Vec<(Ptr, i32)>),
    Mark(Ptr, Ptr),
}

/// Stores planned paths and wall lists so later sub-steps can walk them.
pub fn lay_paths(img: &mut Image, laid: Vec<Laid>) {
    for l in laid {
        let (key, pool, bytes) = match l {
            Laid::Path(mov, nodes) => {
                let n = nodes.len() as i32;
                let mut b = Vec::with_capacity(0x10 + 8 * nodes.len());
                [n, n, 0, 0].iter().for_each(|w| b.extend_from_slice(&w.to_le_bytes()));
                for (x, y) in nodes.iter().rev() {
                    b.extend_from_slice(&x.to_le_bytes());
                    b.extend_from_slice(&y.to_le_bytes());
                }
                (mov | 1, PATH, b)
            }
            Laid::Walls(mov, walls) => (mov | 2, WALLS, encode(&walls)),
            Laid::Mark(hp, combat) => {
                super::listeners::lay_mark(img, hp, combat);
                continue;
            }
        };
        img.synth.insert(key, Obj::new(pool, bytes));
    }
}

fn path_record(img: &Image, mov: Ptr) -> Option<&Obj> {
    img.synth.get(&(mov | 1)).filter(|o| o.pool == PATH && o.bytes.len() >= 0x10)
}

impl MoveCalls for BattleEnv<'_> {
    fn patrol_leg(&mut self, mov: Ptr) -> R<()> {
        let owner = self.ptr(mov, 8, "mov+0x8 owner")?;
        let level = self.ptr(owner, 8, "obj+0x8 level")?;
        self.attempt(|e| crate::waypoint_leg::next_waypoint_leg(e, mov, level))
    }
    fn path_node(&mut self, mov: Ptr, idx: i32) -> R<(i32, i32)> {
        let laid = self.laid.iter().rev().find_map(|l| match l {
            Laid::Path(m, nodes) if *m == mov => Some(nodes),
            _ => None,
        });
        if let Some(nodes) = laid {
            return match usize::try_from(idx).ok().and_then(|i| nodes.get(i)) {
                Some(&p) => Ok(p),
                None => missing("path node past the laid path"),
            };
        }
        // A path laid earlier in this step is only in the current image.
        let Some(rec) = path_record(self.m.img, mov).or_else(|| path_record(self.hp_t?, mov)) else {
            return missing("path record of the movement at t");
        };
        let (count, kept) = (word(&rec.bytes, 0), word(&rec.bytes, 4));
        let k = count - 1 - idx;
        if k < 0 || k >= kept || 0x18 + 8 * k as usize > rec.bytes.len() {
            return missing("path node past the recorded entries");
        }
        let o = 0x10 + 8 * k as usize;
        Ok((word(&rec.bytes, o), word(&rec.bytes, o + 4)))
    }

    fn lay_path(&mut self, mov: Ptr, nodes: &[(i32, i32)]) -> R<()> {
        self.laid.push(Laid::Path(mov, nodes.to_vec()));
        Ok(())
    }

    /// A subtile is blocked when a live building's footprint, shrunk on each side by its margin (none for walls),
    /// covers it.
    fn passable(&mut self, _: Ptr, sx: i32, sy: i32) -> R<bool> {
        footprint_free(self, sx, sy, true)
    }

    /// The battle level's tile map (geom.rs MAP_TILES).
    fn map_tiles(&mut self) -> R<(i32, i32)> {
        Ok((crate::geom::MAP_TILES, crate::geom::MAP_TILES))
    }

    /// The emulated A* map's list (tile_map.rs `objs`).
    fn tile_list(&mut self, tx: i32, ty: i32) -> R<Vec<Ptr>> {
        crate::astar::AstarCalls::tile_objects(self, tx, ty)
    }

    /// The pets of `owner`: characters whose master it is, ordered by id.
    fn pets(&mut self, owner: Ptr) -> R<Vec<Ptr>> {
        let mut v: Vec<(u32, Ptr)> = Vec::new();
        let chars: Vec<Ptr> = self.m.img.objs.of_pool(0).filter(|(_, o)| o.bytes.len() >= 0x60).map(|(a, _)| *a).collect();
        for ch in chars {
            let combat = self.ptr(ch, 0x40, "char+0x40 combat")?;
            if combat != 0 && self.ptr(combat, 0x498, "combat+0x498 master")? == owner {
                v.push((self.i32(ch, 0x30, "char+0x30 gid")? as u32, ch));
            }
        }
        v.sort();
        Ok(v.into_iter().map(|(_, a)| a).collect())
    }

    /// The emulated A* map's subtile bits.
    fn tile_mask(&mut self, tx: i32, ty: i32) -> R<u8> {
        Ok(crate::astar::AstarCalls::tile(self, tx, ty)?.mask)
    }
}

/// `patrol_points::footprint_free` over the image's buildings.
pub(super) fn footprint_free(env: &mut BattleEnv, sx: i32, sy: i32, live: bool) -> R<bool> {
    let map = env.m.img.footprints(env)?;
    let Some(on) = map.on(sx, sy) else { return Ok(false) };
    for &b in on {
        if !live || crate::object::hp_0_test(env, b)? {
            return Ok(false);
        }
    }
    Ok(true)
}
