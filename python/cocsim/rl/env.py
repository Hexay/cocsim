"""The attack as a Gymnasium environment. An action is (kind, token): what to do (army.py KINDS) and, for a troop or a
hero, the deploy point, for a spell the building to aim at (features.py `targets`)."""
import copy

import gymnasium as gym
import numpy as np

from cocsim import Unsupported, content
from cocsim.geometry import deploy_ring, deployable
from cocsim.replay.build import IDS
from cocsim.rl.army import ARMY, KINDS, WAIT, gids
from cocsim.rl.bases import SYMMETRIES, symmetric
from cocsim.rl.features import COLUMNS, GLOBALS, RING, TOKENS, Encoder, targets, vocabulary

WAIT_SUBS, ACT_SUBS = 31, 6     # sub-steps after waiting (half a second) and after a tap (a tenth)


class AttackEnv(gym.Env):
    """One attack per episode on a random base. The reward is the gain in stars + destruction, so an episode's sum is
    stars + destruction (0 to 4). `augment`: also mirror and turn the base."""

    metadata = {"render_modes": []}

    def __init__(self, simulator, bases, augment=False):
        self.simulator, self.bases, self.augment = simulator, bases, augment
        with content.using(simulator.version):
            self.vocab, self.ids = vocabulary(), gids()
        self.action_space = gym.spaces.MultiDiscrete([len(KINDS), TOKENS])
        box = gym.spaces.Box
        self.observation_space = gym.spaces.Dict({
            "tokens": box(-np.inf, np.inf, (TOKENS, COLUMNS), np.float32),
            "types": box(0, len(self.vocab), (TOKENS,), np.int64), "mask": gym.spaces.MultiBinary(TOKENS),
            "overall": box(-np.inf, np.inf, (GLOBALS,), np.float32), "kinds": gym.spaces.MultiBinary(len(KINDS))})

    def reset(self, *, seed=None, options=None):
        """`options`: "base" (index), "symmetry" and "battle_seed" fix what is otherwise drawn."""
        super().reset(seed=seed)
        options, draw = options or {}, self.np_random.integers
        self.base = self.bases[options.get("base", int(draw(len(self.bases))))]
        layout = symmetric_base(self.simulator, self.base["base"],
                                options.get("symmetry", int(draw(SYMMETRIES)) if self.augment else 0))
        plan = {"seed": options.get("battle_seed", int(draw(1 << 30)))}
        with content.using(self.simulator.version):
            ring = deploy_ring(deployable(layout), RING)
            self.encoder = Encoder(self.vocab, self.ids, layout, ring, IDS["buildings"])
        self.scenario = {"base": layout, "army": ARMY, "plan": plan}
        self.session = self.simulator.reset(self.scenario)
        self.placed, self.refused, self.score = False, 0, 0.0
        return self.look(), {"base": self.base["name"]}

    def look(self):
        """The view of the battle as it is now."""
        self.seen = self.session.observe()
        self.view = self.encoder(self.seen, self.placed)
        return self.view

    def fork(self):
        """This battle at this moment, to go another way."""
        twin = copy.copy(self)
        twin.session, twin.encoder = self.session.fork(), self.encoder.fork()
        return twin

    def act(self, kind, token):
        """Gives the action to the battle; why it was refused, if it was."""
        _, method, *_ = KINDS[kind]
        if method is None:
            return None
        where = self.encoder.spots[token].tolist() if targets(kind) else []
        why = getattr(self.session, method)(self.ids[kind], *where)
        self.placed |= why is None
        return why

    def step(self, action):
        kind, token = int(action[0]), int(action[1])
        try:
            self.refused += self.act(kind, token) is not None
            self.session.step(pause(kind))
            self.look()
            # waiting is all that is left: play on to the next choice
            while not self.seen["over"] and self.view["kinds"][WAIT] and self.view["kinds"].sum() == 1:
                self.session.step(WAIT_SUBS)
                self.look()
        except Unsupported as e:
            return self.view, 0.0, False, True, {"unsupported": str(e)}
        score = self.seen["stars"] + self.seen["pct"] / 100
        gain, self.score = score - self.score, score
        return self.view, gain, bool(self.seen["over"]), False, self._result() if self.seen["over"] else {}

    def _result(self):
        return {"base": self.base["name"], "stars": self.seen["stars"], "percent": self.seen["pct"],
                "seconds": self.session.sub * 0.016, "ended_by": self.seen["over"], "refused": self.refused}


def pause(kind):
    """Sub-steps between an action of `kind` and the next choice."""
    return WAIT_SUBS if kind == WAIT else ACT_SUBS


def symmetric_base(simulator, base, k):
    with content.using(simulator.version):
        return symmetric(base, k)
