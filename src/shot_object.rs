//! Builds a new projectile: construction, launch and aim. Visual-only fields are left at 0.
use super::damage2::attack_layer;
use super::fire_aim::set_length;
use super::range::level_index;
use super::gather_key::len2;
use super::mem::{ADDR_MASK, Mem, Ptr, R};
use super::object::combat_getter;
use super::pierce_victim::seed_hash;
use super::shot::ShotCalls;
use super::step::set_u8;
use super::vt::{flies, inset, width, x, y};
use super::target_tests::is_wall;

pub const SIZE: usize = 0x2c8;
pub const TARGET: usize = 0x168;
const AIM: usize = 0x170;
const SHOOTER: usize = 0x158;
const LAYER: usize = 0x1e8;
const OFFSET: usize = 0x190;
const SEED: usize = 0x114;
/// +0x290 of a new projectile whose hit-once list (cap 8, count 0) the driver's add allocates.
pub const NEW_HIT_LIST: Ptr = 0x7f_0000_0000_0000;
/// The run's own hit-once lists (header 0x10, then room for RUN_LIST_ROOM entries): a grow keeps the storage.
pub const RUN_LISTS: Ptr = 0x71_0000_0000_0000;
pub const RUN_LIST_ROOM: i32 = 128;
pub const RUN_LIST_STRIDE: u64 = 0x10 + 8 * RUN_LIST_ROOM as u64;

/// The run's reflect cooldown table (ability +0xc0, 0xc0 bytes) of a newborn reflecting owner `gid`
/// (reflect.rs `reserve_tables`).
pub fn run_reflect_table(gid: u32) -> Ptr {
    0x75_0000_0000_0000 + 0xc0 * gid as u64
}

/// The run's hit-once list of object `gid`.
pub fn run_hit_list(gid: u32) -> Ptr {
    RUN_LISTS + RUN_LIST_STRIDE * gid as u64
}

/// The hit-once list an address of the run's list range lies in.
pub fn run_list_of(a: Ptr) -> Option<Ptr> {
    (RUN_LISTS..RUN_BOUNCE_LISTS).contains(&a).then(|| a - (a - RUN_LISTS) % RUN_LIST_STRIDE)
}
/// Placeholder for a new projectile's list of bounced-to targets, allocated when it is added.
pub const NEW_BOUNCE_LIST: Ptr = 0x7e_0000_0000_0000;
pub const RUN_BOUNCE_LISTS: Ptr = 0x72_0000_0000_0000;
/// The run's bounce-queue points (bounce_queue.rs), 0x20 per projectile gid.
pub const RUN_POINTS: Ptr = 0x73_0000_0000_0000;

/// The ProjectileData words creation reads (overlay, by GlobalID).
pub struct PData {
    pub def: Ptr,
    /// +0xa0 HitSpell (SpellData) and +0xa8 its level
    pub hit_spell: Ptr,
    pub hit_level: i32,
    /// +0x8c StartOffset
    pub start_offset: i32,
    /// +0x90 RandomHitPositionOnCharacters
    pub random_hit: bool,
    /// +0x91 SmallRandomHitPositionOnBuildings
    pub small_hit: bool,
    /// +0x93 SnapTargetToPassable
    pub snap: bool,
    /// +0xd8 ReturningProjectile
    pub returning: bool,
    /// +0xe5 HitsGroundAndAir
    pub both_layers: bool,
    /// +0xe7 PullTarget
    pub pull: bool,
}

pub struct Proj(pub Vec<u8>);

impl Proj {
    pub fn i32(&self, off: usize) -> i32 {
        i32::from_le_bytes(self.0[off..off + 4].try_into().unwrap())
    }

    /// Tag byte dropped, as `Mem::ptr` does: in-flight bytes come from the image with heap tags.
    pub fn ptr(&self, off: usize) -> Ptr {
        u64::from_le_bytes(self.0[off..off + 8].try_into().unwrap()) & ADDR_MASK
    }

    pub fn set_i32(&mut self, off: usize, v: i32) {
        self.0[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn set_ptr(&mut self, off: usize, v: Ptr) {
        self.0[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    pub fn set_u8(&mut self, off: usize, v: u8) {
        self.0[off] = v;
    }

    pub fn pair(&self, off: usize) -> (i32, i32) {
        (self.i32(off), self.i32(off + 4))
    }

    pub fn set_pair(&mut self, off: usize, v: (i32, i32)) {
        self.set_i32(off, v.0);
        self.set_i32(off + 4, v.1);
    }
}

/// An image projectile's words as a `Proj`, to run the construction-time setters on it in flight.
pub fn load(c: &mut impl Mem, p: Ptr) -> R<Proj> {
    let mut bytes = Vec::with_capacity(SIZE);
    for off in (0..SIZE as u64).step_by(4) {
        bytes.extend_from_slice(&(c.read(p + off, 4, "projectile word")? as u32).to_le_bytes());
    }
    Ok(Proj(bytes))
}

/// Writes back the words of `new` that differ from `old` (`load`).
pub fn store(c: &mut impl Mem, p: Ptr, old: &Proj, new: &Proj) -> R<()> {
    for off in (0..SIZE).step_by(4) {
        if new.0[off..off + 4] != old.0[off..off + 4] {
            c.set_i32(p, off as u64, new.i32(off), "projectile word (in flight)")?;
        }
    }
    Ok(())
}

/// The ProjectileData words of an in-flight projectile (+0x18; HitSpell and level from its own +0x1a0 / +0x1a8).
pub fn data_of(c: &mut impl Mem, pr: &Proj) -> R<PData> {
    let def = pr.ptr(0x18);
    let start_offset = c.i32(def, 0x8c, "ProjectileData+0x8c StartOffset")?;
    let mut flag = |off| -> R<bool> { Ok(c.u8(def, off, "ProjectileData flag")? != 0) };
    Ok(PData {
        def, hit_spell: pr.ptr(0x1a0), hit_level: pr.i32(0x1a8), start_offset,
        random_hit: flag(0x90)?, small_hit: flag(0x91)?, snap: flag(0x93)?, returning: flag(0xd8)?, both_layers: flag(0xe5)?, pull: flag(0xe7)?,
    })
}

pub fn construct(c: &mut impl Mem, pd: &PData, owner: Ptr) -> R<Proj> {
    let mut p = Proj(vec![0; SIZE]);
    p.set_ptr(8, c.ptr(owner, 8, "obj+0x8 level")?);
    p.set_ptr(0x18, pd.def);
    p.set_i32(0x28, c.i32(owner, 0x28, "obj+0x28")?);
    p.set_i32(0x2c, c.i32(owner, 0x2c, "obj+0x2c village type")?);
    p.set_ptr(0x150, pd.def + 0x118);
    p.set_ptr(0x1a0, pd.hit_spell);
    p.set_i32(0x1a8, pd.hit_level);
    p.set_i32(0x1c8, -1);
    p.set_i32(LAYER, 1);
    p.set_u8(0x284, 1);
    p.set_i32(0x288, 100);
    p.set_i32(0x2b8, -1);
    Ok(p)
}

/// Whether the shooter's shots penetrate, from an ability or its data.
fn penetrates(c: &mut impl Mem, combat: Ptr) -> R<bool> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = super::object::modifier_lookup(c, owner)?;
    if mods != 0 && super::ability::immunity_check(c, mods, 0x30)? {
        return Ok(true);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(c.u8(data, 0xdc, "data+0xdc PenetratingProjectile")? != 0)
}

/// Sets the source, start point and flight vectors.
pub fn launch(c: &mut impl Mem, p: &mut Proj, pd: &PData, shooter: Ptr, sx: i32, sy: i32) -> R<()> {
    p.set_ptr(SHOOTER, shooter);
    p.set_i32(0x160, c.i32(shooter, 0x30, "obj+0x30 gid")?);
    let combat = combat_getter(c, shooter)?;
    let kind = c.get_type(shooter)?;
    let data = if combat != 0 { c.ptr(combat, 0x18, "combat+0x18 data")? } else { 0 };
    if p.ptr(0x290) == 0 && ((data != 0 && (penetrates(c, combat)? || c.i32(data, 0x128, "data+0x128 ShockwavePushStrength")? > 0))
        || kind == 4 && p.0[0x281] != 0 || kind == 7) {
        p.set_ptr(0x290, NEW_HIT_LIST);
    }
    let so = pd.start_offset.wrapping_mul(512) / 100;
    let mut start = None;
    if combat != 0 {
        let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
        if t != 0 && c.get_type(t)? == 1 {
            let (tx, ty) = (x(c, t)?, y(c, t)?);
            let d = (tx.wrapping_sub(sx).wrapping_mul(tx.wrapping_sub(sx)) as u32)
                .wrapping_add(ty.wrapping_sub(sy).wrapping_mul(ty.wrapping_sub(sy)) as u32);
            if d <= so.wrapping_mul(so) as u32 {
                start = Some((tx, ty));
            }
        }
    }
    let aim = p.pair(AIM);
    let pos = start.unwrap_or_else(|| {
        let v = set_length((aim.0.wrapping_sub(sx.wrapping_mul(8)), aim.1.wrapping_sub(sy.wrapping_mul(8))), so);
        p.set_pair(0x178, v);
        (v.0.wrapping_add(sx), v.1.wrapping_add(sy))
    });
    p.set_pair(0x20, pos);
    p.set_pair(0x188, (0, 0));
    p.set_pair(0x224, pos);
    p.set_u8(0x282, 0);
    p.set_pair(0x24c, (pos.0.wrapping_mul(8), pos.1.wrapping_mul(8)));
    p.set_pair(0x180, (aim.0.wrapping_sub(pos.0.wrapping_mul(8)), aim.1.wrapping_sub(pos.1.wrapping_mul(8))));
    let building = kind == 0;
    if building && data != 0 && c.u8(data, 0xdd, "data+0xdd TargetGroups")? != 0 {
        p.set_u8(0x282, 1);
    }
    if building && pd.returning {
        set_u8(c, shooter, 0x176, 0, "bld+0x176 (returning shot)")?;
    }
    if pd.pull {
        p.set_u8(0x28d, 1);
        if building {
            set_u8(c, shooter, 0x174, 1, "bld+0x174 (pull)")?;
            set_u8(c, shooter, 0x176, 0, "bld+0x176 (pull)")?;
        }
    }
    Ok(())
}

/// Takes the projectile's layer from the shooter when it has a target. True when it set the layer.
fn target_layer(c: &mut impl Mem, p: &mut Proj) -> R<bool> {
    let t = p.ptr(TARGET);
    let tc = if t != 0 { combat_getter(c, t)? } else { 0 };
    if tc == 0 {
        return Ok(false);
    }
    let td = c.ptr(tc, 0x18, "combat+0x18 data")?;
    let sc = combat_getter(c, p.ptr(SHOOTER))?;
    if c.u8(td, 0xd5, "data+0xd5")? == 0 || sc == 0 {
        return Ok(false);
    }
    let mode = level_index(c, p.ptr(8))?;
    p.set_i32(LAYER, attack_layer(c, sc, mode)?);
    Ok(true)
}

/// Shooter combat data +0xd6 (both layers).
fn shooter_both(c: &mut impl Mem, p: &Proj) -> R<bool> {
    // A spell's shot is aimed before it has a shooter.
    let shooter = p.ptr(SHOOTER);
    let sc = if shooter != 0 { combat_getter(c, shooter)? } else { 0 };
    if sc == 0 {
        return Ok(false);
    }
    let d = c.ptr(sc, 0x18, "combat+0x18 data")?;
    Ok(c.u8(d, 0xd6, "data+0xd6")? != 0)
}

/// Aims at a point on the ground.
pub fn aim_at(c: &mut impl Mem, p: &mut Proj, pd: &PData, at: (i32, i32), team: i32, flyer: bool) -> R<()> {
    p.set_i32(0x1c8, team);
    p.set_pair(AIM, (at.0 << 3, at.1 << 3));
    if shooter_both(c, p)? || pd.both_layers {
        p.set_i32(LAYER, 2);
        return Ok(());
    }
    if !target_layer(c, p)? {
        p.set_i32(LAYER, !flyer as i32);
    }
    Ok(())
}

/// Aims at a target. The hit point on a building is pulled toward the shooter and jittered, and on a character it may
/// be offset sideways.
pub fn aim_track(c: &mut impl ShotCalls, p: &mut Proj, pd: &PData, s: (i32, i32), salt: i32, t: Ptr) -> R<()> {
    p.set_ptr(TARGET, t);
    let mut aim = (x(c, t)? << 3, y(c, t)? << 3);
    p.set_i32(LAYER, 1);
    if c.get_type(t)? != 1 {
        let mask = if is_wall(c, t)? || pd.small_hit { 0x3f8 } else { 0x7f8 };
        let h: Vec<u32> = (0..4).map(|i| seed_hash(p.i32(SEED) as u32, salt.wrapping_add(i))).collect();
        let mut off = (s.0.wrapping_mul(8).wrapping_sub(aim.0), s.1.wrapping_mul(8).wrapping_sub(aim.1));
        let lim = width(c, t)?.wrapping_sub(inset(c, t)?).wrapping_mul(0x800).wrapping_sub(0x800);
        if lim.wrapping_mul(lim) < len2(off.0, off.1) {
            off = set_length(off, lim);
        }
        let sign = |v: u32| (v & 1) as i32 * 2 - 1;
        off.0 = off.0.wrapping_add(sign(h[1]).wrapping_mul((h[0] & mask) as i32));
        off.1 = off.1.wrapping_add(sign(h[3]).wrapping_mul((h[2] & mask) as i32));
        aim = (aim.0.wrapping_add(off.0), aim.1.wrapping_add(off.1));
        p.set_pair(OFFSET, off);
        p.set_pair(AIM, aim);
    } else {
        p.set_pair(AIM, aim);
        if flies(c, t)? {
            p.set_i32(LAYER, 0);
        }
        if pd.random_hit {
            random_hit(p, salt);
        }
    }
    target_layer(c, p)?;
    if shooter_both(c, p)? || pd.both_layers {
        p.set_i32(LAYER, 2);
    }
    if pd.snap && let Some(at) = c.snap_passable(p.i32(AIM) >> 3, p.i32(AIM + 4) >> 3, 0x600)? {
        p.set_pair(AIM, (at.0 << 3, at.1 << 3));
        p.set_pair(OFFSET, (at.0.wrapping_sub(x(c, t)?) << 3, at.1.wrapping_sub(y(c, t)?) << 3));
    }
    Ok(())
}

/// Offsets the hit point sideways, across the line of flight, by a pseudo-random amount.
fn random_hit(p: &mut Proj, salt: i32) {
    let aim = p.pair(AIM);
    let pos = p.pair(0x20);
    let v = (aim.0 >> 3, aim.1 >> 3);
    p.set_pair(0x178, v);
    let sq = len2(v.0.wrapping_sub(pos.0), v.1.wrapping_sub(pos.1));
    let d = if sq == i32::MAX { 0xffff } else { crate::geom::isqrt(sq as i64) as i32 };
    let o = super::fire_aim::rotate((aim.0.wrapping_sub(pos.0.wrapping_mul(8)), aim.1.wrapping_sub(pos.1.wrapping_mul(8))), 90);
    let o = set_length(o, 0x40);
    let m = ((seed_hash(p.i32(SEED) as u32, salt) as i32) & (d / 10)).wrapping_sub(d / 20);
    p.set_pair(OFFSET, (o.0.wrapping_mul(m) / 64, o.1.wrapping_mul(m) / 64));
}
