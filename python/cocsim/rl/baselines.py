"""Attackers without learning, which the policy has to beat. `choose` maps views to a `Choice` each."""
from collections import namedtuple

import numpy as np

from cocsim.rl.army import LABELS, WAIT
from cocsim.rl.features import SPANS, targets

Choice = namedtuple("Choice", "action")

RING, BLDG, UNIT = SPANS["ring"], SPANS["buildings"], SPANS["units"]
X, HP, AIR_DPS, RANGE, ENEMY = slice(0, 2), 2, 4, 6, 7
KIND = {label: i for i, label in enumerate(LABELS)}
SPREAD = [0, 1, -1, 2, -2, 3, -3, 4, -4, 5]      # deploy points either side of the middle of the line


class RandomAttacker:
    def __init__(self, seed=0):
        self.rng = np.random.default_rng(seed)

    def choose(self, views):
        return [Choice(self._one(v)) for v in views]

    def _one(self, view):
        kind = int(self.rng.choice(np.flatnonzero(view["kinds"])))
        span = targets(kind)
        return kind, int(self.rng.choice(np.flatnonzero(view["mask"][span]) + span.start)) if span else 0


class ScriptedAttacker:
    """All Lightning on one air defense, then heroes and a line of dragons with balloons behind, from the side where the
    fewest air defenses reach; Rage on the building the dragons are closest to, once they are inside."""

    def choose(self, views):
        return [Choice(self._one(v)) for v in views]

    def _one(self, view):
        x, mask, kinds = view["tokens"], view["mask"], view["kinds"]
        ring = np.flatnonzero(mask[RING]) + RING.start
        blds = np.flatnonzero(mask[BLDG])
        air = blds[x[blds, AIR_DPS] > 0]
        if kinds[KIND["Lightning"]] and len(air):
            return KIND["Lightning"], int(air[np.argmax(x[air, AIR_DPS] / x[air, HP])])
        dragons = int(round(view["overall"][4 + KIND["Dragon"]] * 10))
        if ring.size:
            middle = self._side(x, ring, air)
            for label in ("Dragon", "Balloon", "King", "Queen"):
                if kinds[KIND[label]]:
                    i = 10 - dragons if label == "Dragon" else 0
                    return KIND[label], int(ring[(middle + SPREAD[i % len(SPREAD)]) % len(ring)])
        own = np.flatnonzero(mask[UNIT]) + UNIT.start
        own = own[x[own, ENEMY] == 0]
        for label in ("King ability", "Queen ability"):
            if kinds[KIND[label]] and own.size and x[own, HP].min() < 0.5:
                return KIND[label], 0
        if kinds[KIND["Rage"]] and own.size and blds.size and view["overall"][1] > 0.15:
            centre = x[own, X].mean(0)
            return KIND["Rage"], int(blds[np.argmin(((x[blds, X] - centre) ** 2).sum(1))])
        return (WAIT if kinds[WAIT] else int(np.flatnonzero(kinds)[0])), int(ring[0]) if ring.size else 0

    @staticmethod
    def _side(x, ring, air):
        """The deploy point, by position in `ring`, whose surroundings the least air damage covers."""
        away = np.linalg.norm(x[ring, None, X] - x[None, air, X], axis=-1)
        threat = (x[air, AIR_DPS] / (0.2 + away)).sum(1)
        near = sum(np.roll(threat, k) for k in range(-4, 5))
        return int(np.argmin(near))
