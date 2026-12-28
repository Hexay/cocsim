//! The ground movement pathfinder: wall pricing, tile A*, subtile refinement, straight-line shortcuts and the wall
//! list.
pub(crate) mod cache;
mod entry;
mod find;
mod heap;
mod los;
mod tile;
pub(crate) mod walls;

pub use entry::pathfind;
pub use tile::{passable, subtile_cost};

use super::mem::{Mem, Ptr, R, missing};

pub const INF: i32 = 0x7fff_ffff;

/// A tile record's words the pathfinder reads: +0 cost (max of the tile objects' vt+0xc0), +0xa subtile-blocked
/// bits (bit `i + 2j` for subtile (i, j)), +0xb flags (bit 0 jumped wall, bit 2 wall).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tile {
    pub cost: i32,
    pub mask: u8,
    pub flags: u8,
}

/// Inputs a path search needs beyond the movement component: the tile map and pathfinder settings.
pub trait AstarCalls: Mem {
    /// Tile map +0 / +4: size in tiles.
    fn map_size(&mut self) -> R<(i32, i32)>;
    /// The record of tile (tx, ty), inside the map.
    fn tile(&mut self, tx: i32, ty: i32) -> R<Tile>;
    /// Tile +0x10 object list (count +0x1c).
    fn tile_objects(&mut self, tx: i32, ty: i32) -> R<Vec<Ptr>>;
    /// The tile rooms of the map (tile +4 / +6, goal_map.rs).
    fn rooms(&mut self) -> R<std::sync::Arc<super::goal_map::Rooms>>
    where
        Self: Sized,
   ;
    fn fine_straight(&mut self) -> R<bool>;
    /// Pathfinder +0x168 `[x + W·y]` step percent; None when the array is null.
    fn step_pct(&mut self, tx: i32, ty: i32) -> R<Option<i32>>;
    fn kept_path(&mut self, _: cache::Key) -> R<Option<std::sync::Arc<[i32]>>>;
    fn keep_path(&mut self, _: cache::Key, tiles: &[i32]);
    fn frozen(&mut self, owner: Ptr) -> R<bool>;
    /// `[level + 0x608]` set (gated walls; picks wall mode 0x12 over 0x11).
    fn level_gates(&mut self, level: Ptr) -> R<bool>;
    /// Whether the tile's first wall is a live gate that is open for this gate mode.
    fn gate_open(&mut self, tx: i32, ty: i32) -> R<bool>
    where
        Self: Sized,
    {
        for o in self.tile_objects(tx, ty)? {
            if !super::target_tests::is_wall(self, o)? {
                continue;
            }
            let level = self.ptr(o, 8, "wall+0x8 level")?;
            if !super::object::hp_0_test(self, o)? || !self.level_gates(level)? {
                return Ok(false);
            }
            return missing("unsupported gate mode");
        }
        Ok(false)
    }
}

/// The pathfinder object's working words (offsets of `[x3 + 0x20]`).
pub struct Pf {
    /// +0x10: walls are priced (cost < INF passes); clear, any cost ≥ 1 is a blocker.
    pub priced: bool,
    /// +0x11: the last findPath was straight (start and goal tiles only, no corridor pass).
    pub straight: bool,
    /// +0x12.
    pub fine: bool,
    /// +0x14: wall mode (0x10..0x13) or wall multiplier (0x100, WallMovementCost).
    pub mode: i32,
    /// +0x158 / +0x15c: size in tiles.
    pub w: i32,
    pub h: i32,
    /// +0x18 (count +0x38): opened tiles while searching, then the tile path goal first (start appended).
    pub list: Vec<i32>,
    /// +0x20: tile parents in the A*, subtile parents after the corridor pass.
    pub parent: Vec<i32>,
    /// +0x28: tile keys in the A*, subtile distances after the corridor pass.
    pub key: Vec<i32>,
    /// +0x3c / +0x40: goal tile.
    pub goal: (i32, i32),
    /// +0x48 (count +0x50): A* heap, then the corridor's open list.
    pub heap: Vec<i32>,
    /// +0x150: 0 new, 1 open, 2 closed.
    pub state: Vec<i32>,
}

impl Pf {
    pub fn new(w: i32, h: i32, fine: bool) -> Pf {
        let n = (4 * w * h).max(0) as usize;
        Pf { priced: true, straight: false, fine, mode: 0x100, w, h, list: Vec::new(), parent: vec![-1; n],
             key: vec![0; n], goal: (0, 0), heap: Vec::new(), state: vec![0; n] }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathOut {
    /// mov +0x80 / +0x84: the start subtile; None when it returned before setting it (frozen, no speed).
    pub start: Option<(i32, i32)>,
    /// mov +0x88 / +0x8c: the goal subtile as findPath left it (snapped); set with `start`.
    pub goal: Option<(i32, i32)>,
    /// mov +0x90 (count +0x9c), memory order: [0] = the goal, last = the next node (1/512 tile).
    pub nodes: Vec<(i32, i32)>,
    /// mov +0xa8: polyline length from the exact start through the nodes.
    pub length: i32,
    /// mov +0xc0 / +0xd0 (count +0xcc / +0xdc): walls on the path with the path length before their node.
    pub walls: Vec<(Ptr, i32)>,
    /// mov +0x131: a wall on the path was skipped as jumped (+0x120 > 0, non-siege).
    pub jumped_wall: bool,
    /// The return value: a path was laid.
    pub found: bool,
    /// No path from a non-passable start: the caller then runs stuck_rescue.rs `path_rescue`.
    pub stuck: bool,
}

fn isqrt(n: i32) -> i32 {
    (n.max(0) as u32).isqrt() as i32
}

/// Distance with each axis clamped to 46340 and the squared sum saturated.
pub fn seg_len(a: (i32, i32), b: (i32, i32)) -> i32 {
    let (dx, dy) = (b.0.wrapping_sub(a.0), b.1.wrapping_sub(a.1));
    if !(-46340..=46340).contains(&dx) || !(-46340..=46340).contains(&dy) {
        return isqrt(INF);
    }
    let (x2, y2) = (dx * dx, dy * dy);
    isqrt(if y2 < (x2 ^ INF) { x2 + y2 } else { INF })
}
