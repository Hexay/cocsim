//! Which combat fields the combat pass computes itself and which are copied from the recorded next state.
pub struct Field {
    pub off: u64,
    pub size: u64,
    /// per-slot fields repeat `count` times at `size` stride
    pub count: u64,
}

const fn f(off: u64, size: u64, count: u64) -> Field {
    Field { off, size, count }
}

pub const FIELDS: &[Field] = &[
    f(0x20, 4, 1), // +0x20 scan clock
    f(0x24, 4, 1), // +0x24 slots
    f(0x28, 8, 8), // +0x28 target
    f(0x78, 8, 1), // +0x78 goal
    f(0x98, 4, 1), // +0x98 damage stage
    f(0x9c, 4, 1), // +0x9c ammo
    f(0xa8, 4, 1), // +0xa8 aim x
    f(0xac, 4, 1), // +0xac aim y
    f(0xc4, 4, 1), // +0xc4 list A count
    f(0xe4, 4, 1), // +0xe4 list B count
    f(0x104, 4, 1), // +0x104 list C count
    f(0x110, 4, 2), // +0x110 shots / +0x114 hits on target
    f(0x118, 4, 8), // +0x118 wind
    f(0x140, 4, 8), // +0x140 cool
    f(0x168, 4, 8), // +0x168 burst
    f(0x190, 4, 1), // +0x190 prepare
    f(0x194, 4, 2), // +0x194 summon cooldown / hold
    f(0x1a8, 4, 8), // +0x1a8 pick lock
    f(0x1d0, 4, 8), // +0x1d0 forget
    f(0x1f8, 4, 8), // +0x1f8 kill cooldown
    f(0x22c, 4, 1), // +0x22c candidates
    f(0x23c, 4, 1), // +0x23c alert
    f(0x240, 4, 1), // +0x240
    f(0x244, 4, 3), // +0x244 boost timers
    f(0x250, 4, 5), // +0x250 boost values / +0x25c timer
    f(0x268, 4, 1), // +0x268 ammo countdown
    f(0x278, 4, 1), // +0x278 hide countdown
    f(0x27c, 1, 1), // +0x27c hidden
    f(0x27e, 1, 1), // +0x27e active
    f(0x27f, 1, 1), // +0x27f provoked
    f(0x280, 1, 1), // +0x280 attacked
    f(0x281, 1, 2), // +0x281 summoning / +0x282 summon hold
    f(0x292, 1, 1), // +0x292 siege order
    f(0x297, 1, 8), // +0x297 pending loss
    f(0x2a1, 1, 1), // +0x2a1 drop armed
    f(0x2a8, 4, 1), // +0x2a8 retarget mod
    f(0x2a5, 1, 1), // +0x2a5 builder home
    f(0x2a6, 1, 1), // +0x2a6 radius marked
    f(0x328, 4, 1), // +0x328 Warden refresh
    f(0x32c, 4, 1), // +0x32c leash
    f(0x330, 8, 1), // +0x330
    f(0x338, 8, 1), // +0x338 group target
    f(0x38c, 4, 1), // +0x38c group count
    f(0x390, 8, 1), // +0x390
    f(0x3e0, 4, 1), // +0x3e0 boost
    f(0x3e4, 4, 1), // +0x3e4 boost timer
    f(0x3e8, 4, 1), // +0x3e8 boost
    f(0x3ec, 4, 1), // +0x3ec boost timer
    f(0x3f0, 4, 8), // +0x3f0 Damage2 wait
    f(0x418, 4, 8), // +0x418 Damage2 x
    f(0x440, 4, 8), // +0x440 Damage2 y
    f(0x468, 4, 1), // +0x468 wake timer
    f(0x46c, 4, 1), // +0x46c housing seen
    f(0x498, 8, 1), // +0x498 master
    f(0x478, 4, 1), // +0x478 activation delay
    f(0x4a0, 8, 1), // +0x4a0 builder hut
    f(0x4a8, 1, 1), // +0x4a8
    f(0x4bc, 4, 1), // +0x4bc override cooldown
    f(0x4c8, 4, 1), // +0x4c8 activation ticks
];

/// Hitpoint countdowns and the ticks since the last hit. A hit also resets the latter.
pub const HP_FIELDS: &[Field] = &[
    f(0x1c, 4, 1), // hp+0x1c current max hp
    f(0x28, 4, 1), // hp+0x28 regen ms
    f(0x2c, 4, 1), // hp+0x2c ticks since hit
    f(0x34, 4, 5), // hp+0x34..+0x44 max-HP change
    f(0x5c, 4, 3), // hp+0x5c / +0x60 / +0x64 poison
    f(0x98, 4, 1), // hp+0x98 extra life
    f(0x10c, 4, 1), // hp+0x10c team timer
    f(0x114, 4, 1), // hp+0x114 decay per tick
    f(0x118, 4, 1), // hp+0x118 countdown
    f(0x120, 4, 2), // hp+0x120 / +0x124 countdowns
];

/// Hitpoint fields written by hits.
pub const HIT_FIELDS: &[Field] = &[
    f(0x20, 4, 1), // hp+0x20 hp
    f(0x31, 1, 1), // hp+0x31 revived
    f(0x9c, 4, 1), // hp+0x9c
    f(0xa0, 4, 24), // hp+0xa0 / +0xc0 / +0xe0 heal stack
    f(0x100, 4, 1), // hp+0x100 damage taken
    f(0x104, 4, 1), // hp+0x104 units spawned by damage
    f(0x110, 4, 1), // hp+0x110 hits taken
    f(0x128, 4, 1), // hp+0x128 damage spawns
];

/// Combat fields updated on the sub-ticks between logic ticks.
pub const SUB_COMBAT_FIELDS: &[Field] = &[
    f(0x118, 4, 8), // +0x118 wind
    f(0x478, 4, 1), // +0x478 activation delay
    f(0xa8, 4, 2), // +0xa8 group heading / slew
    f(0x330, 8, 1), // +0x330 group aim
    f(0x338, 8, 1), // +0x338 group target
    f(0x390, 8, 1), // +0x390 group anchor
    f(0x398, 8, 1), // +0x398 group start
    // group member count
    f(0x38c, 4, 1), // +0x38c group count
];

/// Movement component fields.
pub const MOVE_FIELDS: &[Field] = &[
    f(0x34, 4, 3), // mov+0x34 timer values
    f(0x40, 4, 3), // mov+0x40 timers
    f(0x6c, 4, 1), // mov+0x6c heading
    f(0x70, 4, 2), // mov+0x70 position
    f(0x78, 4, 2), // mov+0x78 segment vector
    f(0x9c, 4, 1), // mov+0x9c path count
    f(0xa8, 4, 1), // mov+0xa8 path left
    f(0xac, 4, 2), // mov+0xac segment start
    f(0xb4, 4, 2), // mov+0xb4 segment length / progress
    f(0xe0, 4, 6), // mov+0xe0 modifier durations
    f(0xf8, 4, 6), // mov+0xf8 modifier values
    f(0x110, 4, 1), // mov+0x110 pause
    f(0x128, 4, 2), // mov+0x128 push ms / magnitude
    f(0x150, 4, 1), // mov+0x150 repath delay
    f(0x158, 4, 1), // mov+0x158 rest clock
    f(0x164, 4, 1), // mov+0x164 waypoint
    f(0x19b, 1, 1), // mov+0x19b chasing
    f(0x4c, 4, 4), // mov+0x4c leap start / end
    f(0x5c, 4, 1), // mov+0x5c leap remaining
    f(0x160, 4, 1), // mov+0x160 jump spell
    f(0x1a5, 1, 1), // mov+0x1a5 re-hide pending
    f(0x1a8, 4, 1), // mov+0x1a8 re-hide ms
];

/// Character fields written when the position is synced.
pub const CHAR_FIELDS: &[Field] = &[
    f(0x20, 4, 2), // char+0x20 position
    f(0x118, 4, 1), // char+0x118 stun
];

/// Fields of projectiles in flight and landing, and of spells.
pub const SPELL_FIELDS: &[Field] = &[
    f(0x138, 4, 6), // spell+0x138 pulse clock / +0x13c deploy clock / +0x140 charge clock / +0x144 strikes / +0x148 pulses / +0x14c
    f(0x154, 4, 2), // spell+0x154 strike offset
    f(0x15c, 1, 3), // spell+0x15c first update / +0x15d deployed / +0x15e ended
    f(0x162, 1, 2), // spell+0x162 / +0x163 pulsed
    f(0x1b8, 4, 1), // spell+0x1b8
];

pub const PROJ_FIELDS: &[Field] = &[
    f(0x20, 4, 2), // proj+0x20 position
    f(0x130, 8, 4), // proj+0x130 group ids / +0x140 group hits
    f(0x168, 8, 1), // proj+0x168 target
    f(0x170, 4, 2), // proj+0x170 aim
    f(0x178, 4, 6), // proj+0x178 vector / +0x180 launch vector / +0x188 step
    f(0x1e4, 1, 1), // proj+0x1e4 arrived
    f(0x22c, 4, 3), // proj+0x22c speed term / +0x230 zone / +0x234 start delay
    f(0x240, 4, 2), // proj+0x240 age / +0x244 damage delay
    f(0x248, 1, 1), // proj+0x248 started
    f(0x24c, 4, 2), // proj+0x24c position
    f(0x2a4, 4, 1), // proj+0x2a4 retarget timer
];

pub const ABILITY_CLOCK_FIELDS: &[Field] = &[f(0xf0, 4, 2)]; // ability+0xf0 clock / +0xf4 active clock
pub const LEVEL_FIELDS: &[Field] = &[
    f(0x60, 4, 2), // level+0x60 sub-step / +0x64 logic tick
    f(0x248, 4, 1), // level+0x248 sub-steps
];
/// Turret rotation of buildings between logic ticks.
pub const SLEW_FIELDS: &[Field] = &[
    f(0x15c, 4, 1), // bld+0x15c turret angle
    f(0x177, 1, 1), // bld+0x177 slewed
];
/// Logic step only (object ticks, trigger list).
pub const BUILDING_CLOCK_FIELDS: &[Field] = &[
    f(0x160, 4, 1), // bld+0x160 timer
    f(0x198, 4, 2), // bld+0x198 aura capacity / +0x19c count
    f(0x1a0, 4, 1), // bld+0x1a0 dead ms
];
pub const CHAR_CLOCK_FIELDS: &[Field] = &[
    f(0x130, 4, 3), // char+0x130 dead ms / +0x134 age / +0x138 evolve clock
    f(0x144, 4, 2), // char+0x144 deploy delay / +0x148 spawn idle
    f(0x14c, 1, 1), // char+0x14c held
    f(0x150, 4, 1), // char+0x150 no-clip
    f(0x18d, 1, 1), // char+0x18d spawn idle pending
    f(0x194, 1, 2), // char+0x194 emerging
    f(0x1d0, 4, 1), // char+0x1d0 lifetime
];

/// Every (byte offset, length) instance of a table, slots unrolled.
pub fn instances_of(t: &'static [Field]) -> impl Iterator<Item = (u64, u64)> {
    t.iter().flat_map(|f| (0..f.count).map(move |i| (f.off + i * f.size, f.size)))
}

/// Byte offsets inside a component that the pass owns.
pub fn owned_bytes_of(t: &'static [Field]) -> Vec<u64> {
    instances_of(t).flat_map(|(o, n)| o..o + n).collect()
}
