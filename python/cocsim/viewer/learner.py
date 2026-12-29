"""The learning environment's battles (rl/env.py), as game.py plays them: its army and its attackers' odds."""
import copy

from cocsim import content
from cocsim.rl import army
from cocsim.rl.env import pause
from cocsim.rl.features import targets
from cocsim.viewer.armies import Kind
from cocsim.viewer.attack import Attack

TOP_PLACES = 60         # places of a kind worth drawing


class LearnerAttack(Attack):
    """`env` is an AttackEnv that has been reset."""

    def __init__(self, env):
        self.env = env
        with content.using(env.simulator.version):
            cards = [Kind(label, method, table or "", name or "", id, count)
                     for (label, method, table, name, count), id in zip(army.KINDS, army.gids())]
            super().__init__(env.session, env.scenario["base"], cards)

    def fork(self):
        twin = copy.copy(self)
        twin.env = self.env.fork()
        twin.session = twin.env.session
        return twin

    def act(self, kind, where):
        refused = super().act(kind, where)
        self.env.placed |= refused is None
        return refused

    def choose(self, mind):
        if not hasattr(mind, "choose"):
            return super().choose(mind)
        env = self.env
        env.look()
        self.look()
        thought = mind.explain(env.view) if hasattr(mind, "explain") else {
            "kinds": None, "wheres": [[] for _ in self.kinds], "value": None}
        kind, token = mind.choose([env.view])[0].action
        spots = env.encoder.spots
        places = [[[*spots[t].tolist(), p] for t, p in sorted(w, key=lambda tp: -tp[1])[:TOP_PLACES]] for w in thought["wheres"]]
        where = spots[token].tolist() if targets(kind) else None
        refused = env.act(kind, token)
        return {"kind": kind, "where": where, "kinds": thought["kinds"], "places": places, "value": thought["value"]}, \
            refused, pause(kind)
