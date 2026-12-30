"""What the policy sees: one token per building, unit, spell and deploy point, all from the attacker's observation."""
import copy

import numpy as np

from cocsim import content
from cocsim.geometry import MAP, TILE, footprint
from cocsim.rl.army import ABILITY_KINDS, KINDS, RING_KINDS, SPELL_KINDS, WAIT, left

BUILDINGS, UNITS, SPELLS, RING = 100, 40, 8, 48
SPANS = {"buildings": slice(0, BUILDINGS), "units": slice(BUILDINGS, BUILDINGS + UNITS),
         "spells": slice(BUILDINGS + UNITS, BUILDINGS + UNITS + SPELLS),
         "ring": slice(BUILDINGS + UNITS + SPELLS, BUILDINGS + UNITS + SPELLS + RING)}
TOKENS = SPANS["ring"].stop
WALL = "Wall"
# x, y, hitpoints left, hitpoints, damage to air, damage to ground, range, enemy, Town Hall, one per span
COLUMNS = 9 + len(SPANS)
GLOBALS = 4 + 2 * len(KINDS)
BATTLE_SUBS = 11_250    # three minutes


def vocabulary():
    """{GlobalID: token type}; 0 is a deploy point."""
    ids = sorted({g for t in ("buildings", "characters", "heroes", "spells") for g in content.names(t)})
    return {g: i + 1 for i, g in enumerate(ids)}


def _stats(name, level, alt):
    row = content.table("buildings")[name][level - 1]
    pre = "Alt" if alt and (row.get("AltAttackRange") or row.get("AltDPS")) else ""
    dps = (row.get(pre + "DPS") or row.get("DPS") or 0) / 300
    return (dps * bool(row.get(pre + "AirTargets")), dps * bool(row.get(pre + "GroundTargets")),
            (row.get(pre + "AttackRange") or 0) / 1400)


class Encoder:
    """Turns one base's observations into arrays. Building ids count from the first of the base's list."""

    def __init__(self, vocab, ids, base, ring, first_id):
        self.vocab, self.ids, self.ring, self.first_id = vocab, ids, ring, first_id
        rows = base["buildings"]
        self.wall = [r["name"] == WALL for r in rows]
        self.half = [np.array(footprint("buildings", r["name"])) / 2 for r in rows]
        self.stats = [_stats(r["name"], r["level"], r.get("alt_mode")) for r in rows]
        self.hall = [r["name"] == "Town Hall" for r in rows]
        self.spots = np.zeros((TOKENS, 2), np.int32)      # each token's position in 1/512 tile

    def fork(self):
        twin = copy.copy(self)
        twin.spots = self.spots.copy()
        return twin

    def __call__(self, seen, placed_any):
        x = np.zeros((TOKENS, COLUMNS), np.float32)
        types, mask = np.zeros(TOKENS, np.int64), np.zeros(TOKENS, bool)
        self.spots[:] = 0

        def put(at, gid, px, py, *values):
            self.spots[at] = px, py
            types[at], mask[at] = self.vocab.get(gid, 0), True
            x[at, :2] = px / TILE / (MAP / 2) - 1, py / TILE / (MAP / 2) - 1
            x[at, 2:2 + len(values)] = values
        standing = [b for b in seen["buildings"] if b[5] > 0 and not self.wall[b[0] - self.first_id]]
        for at, (gid, data, _, px, py, hp, full, *_) in enumerate(standing[:BUILDINGS]):
            i = gid - self.first_id
            half = self.half[i] * TILE
            put(at, data, px + half[0], py + half[1], hp / full, np.log1p(full / 100) / 10, *self.stats[i], 1, self.hall[i])
        alive = sorted((u for u in seen["units"] if u[5] > 0), key=lambda u: (u[7], u[0]))[:UNITS]
        for at, (_, data, _, px, py, hp, full, team, *_) in enumerate(alive, SPANS["units"].start):
            put(at, data, px, py, hp / max(full, 1), np.log1p(full / 100) / 10, 0, 0, 0, team)
        for at, (_, data, _, px, py, team) in enumerate(seen["spells"][-SPELLS:], SPANS["spells"].start):
            put(at, data, px, py, 1, 0, 0, 0, 0, team)
        for at, spot in enumerate(self.ring, SPANS["ring"].start):
            if spot:
                put(at, 0, spot[0] * TILE, spot[1] * TILE)
        for i, span in enumerate(SPANS.values()):
            x[span, 9 + i] = mask[span]
        kinds, counts = self._legal(seen, mask, placed_any)
        time = 1 if seen["time_left"] is None else seen["time_left"] / BATTLE_SUBS
        overall = [time, seen["pct"] / 100, seen["stars"] / 3, seen["town_hall"],
                   *(n / max(k[4], 1) for n, k in zip(counts, KINDS)), *kinds]
        return {"tokens": x, "types": types, "mask": mask, "overall": np.array(overall, np.float32), "kinds": kinds}

    def _legal(self, seen, mask, placed_any):
        counts = left(seen["army"], self.ids)
        kinds = np.zeros(len(KINDS), bool)
        kinds[RING_KINDS] = [counts[k] > 0 and mask[SPANS["ring"]].any() for k in RING_KINDS]
        # nothing changes before the first troop, and a spell would start the clock with no attack under way
        kinds[SPELL_KINDS] = [counts[k] > 0 and mask[SPANS["buildings"]].any() for k in SPELL_KINDS]
        kinds[ABILITY_KINDS] = [self.ids[k] in seen["abilities"] for k in ABILITY_KINDS]
        kinds[WAIT] = placed_any or not kinds.any()
        return kinds, counts


def targets(kind):
    """The tokens an action of `kind` may point at, None for a kind without a place."""
    return SPANS["ring"] if kind in RING_KINDS else SPANS["buildings"] if kind in SPELL_KINDS else None
