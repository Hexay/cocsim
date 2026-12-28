//! Runs A* path finding over the simulator's own tile map when a unit re-plans its path.
use super::env::BattleEnv;
use super::env_move::Laid;
use super::walls_record::{WALLS, decode, live};
use crate::astar::cache::Key;
use crate::astar::{AstarCalls, PathOut, Tile, pathfind};
use crate::mem::{Mem, Ptr, R, missing};
use crate::tile_map::{TileMap, tile_map};

impl BattleEnv<'_> {
    fn emu(&mut self) -> R<&TileMap> {
        if self.astar_map.is_none() {
            let img = self.m.img;
            self.astar_map = Some(tile_map(self, img)?);
        }
        Ok(self.astar_map.as_ref().unwrap())
    }

    /// Returns the path nodes in storage order and records the walls on the path for `path_walls` and `last_wall`.
    pub fn ported_path(&mut self, mov: Ptr, goal: (i32, i32), exact: bool) -> R<Vec<(i32, i32)>> {
        let out = pathfind(self, mov, goal, exact as u32)?;
        self.fallbacks.push("path search A* <- rebuilt tile map".into());
        self.lay_result(mov, out)
    }

    pub(super) fn lay_result(&mut self, mov: Ptr, out: PathOut) -> R<Vec<(i32, i32)>> {
        if out.jumped_wall {
            // Set when the path goes over a jumped wall. Path resets clear it.
            self.write(mov + 0x131, 1, 1, "mov+0x131 path over a jumped wall")?;
        }
        if let (Some(s), Some(g)) = (out.start, out.goal) {
            for (off, v) in [(0x80, s.0), (0x84, s.1), (0x88, g.0), (0x8c, g.1)] {
                self.set_i32(mov, off, v, "mov+0x80..0x8c A* start / goal subtile")?;
            }
        }
        self.set_walls(mov, out.walls)?;
        Ok(out.nodes)
    }

    /// The wall list (+0xc0) and its distances (+0xd0) are heap, kept as the Walls record; their counts are image
    /// words.
    pub(super) fn set_walls(&mut self, mov: Ptr, walls: Vec<(Ptr, i32)>) -> R<()> {
        let n = walls.len() as i32;
        self.set_i32(mov, 0xcc, n, "mov+0xcc wall count")?;
        self.set_i32(mov, 0xdc, n, "mov+0xdc wall distance count")?;
        self.laid.push(Laid::Walls(mov, walls));
        Ok(())
    }

    /// The unit's wall list: the one laid this sub-step, else the recorded one.
    pub(super) fn walls(&mut self, mov: Ptr) -> R<Vec<(Ptr, i32)>> {
        let laid = self.laid.iter().rev().find_map(|l| match l {
            Laid::Walls(m, w) if *m == mov => Some(w.clone()),
            _ => None,
        });
        let w = match laid {
            Some(w) => w,
            None => match self.t1.and_then(|t| t.synth.get(&(mov | 2))).filter(|o| o.pool == WALLS) {
                Some(o) => decode(&o.bytes),
                None => return missing("Walls record of the movement"),
            },
        };
        let n = self.i32(mov, 0xcc, "mov+0xcc wall count")?;
        live(w, n).map_or_else(|| missing("wall count +0xcc past the kept walls"), Ok)
    }
}

impl AstarCalls for BattleEnv<'_> {
    fn map_size(&mut self) -> R<(i32, i32)> {
        let m = self.emu()?;
        Ok((m.w, m.h))
    }
    fn tile(&mut self, tx: i32, ty: i32) -> R<Tile> {
        let m = self.emu()?;
        Ok(m.tiles[(tx + ty * m.w) as usize])
    }
    fn tile_objects(&mut self, tx: i32, ty: i32) -> R<Vec<Ptr>> {
        let m = self.emu()?;
        Ok(m.objs[(tx + ty * m.w) as usize].clone())
    }
    fn rooms(&mut self) -> R<std::sync::Arc<crate::goal_map::Rooms>> { Ok(self.emu()?.rooms()) }
    fn fine_straight(&mut self) -> R<bool> { Ok(true) }
    fn step_pct(&mut self, _: i32, _: i32) -> R<Option<i32>> { Ok(None) }
    fn kept_path(&mut self, key: Key) -> R<Option<std::sync::Arc<[i32]>>> {
        self.emu()?;
        let mut paths = self.m.img.paths.borrow_mut();
        paths.follow(self.astar_map.as_ref().unwrap());
        Ok(paths.get(key))
    }
    fn keep_path(&mut self, key: Key, tiles: &[i32]) { self.m.img.paths.borrow_mut().put(key, tiles) }
    fn level_gates(&mut self, _: Ptr) -> R<bool> { Ok(false) }
    fn frozen(&mut self, owner: Ptr) -> R<bool> { crate::combat_tick::frozen(self, owner) }
}
