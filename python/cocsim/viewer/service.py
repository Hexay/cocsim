"""The viewer's games: starting, playing, tapping and forking them. server.py is the HTTP side."""
import functools
import itertools
from collections import OrderedDict
from pathlib import Path

import cocsim
from cocsim import content
from cocsim.viewer import armies, villages
from cocsim.viewer.attack import Attack, autopilot, before
from cocsim.viewer.game import Game

KEPT = 12               # games; older ones are forgotten
LEARNER_TOWN_HALL = 9   # what rl/army.py is for
HIGHEST = 19
LEAD_SUBS = 90          # shown before a recorded battle's first tap


class Games:
    def __init__(self, checkpoint: Path | None = None):
        self.simulator = cocsim.Simulator()
        self.index = villages.load_index()
        self.minds = {"auto": autopilot, "person": None}
        if checkpoint:
            from cocsim.rl.policy import PolicyAttacker
            self.minds["policy"] = PolicyAttacker.load(checkpoint, greedy=False)
        self.art = content.home() / "art" / self.simulator.version
        self.games, self.numbers = OrderedDict(), itertools.count(1)
        self.villages = functools.lru_cache(4)(villages.load_villages)

    def menu(self):
        """{"minds": [name], "villages": [{"townHall", "names"}], "replays": [{"name", "attacker", "defender", "choice"}],
        "rosters": [{"townHall", ...armies.roster, "suggested": choice}]}. The policy attacks Town Hall 9 only, with an army
        of its own."""
        with content.using(self.simulator.version):
            return {"minds": list(self.minds),
                    "villages": [{"townHall": int(t), "names": names} for t, names in self.index["villages"].items()],
                    "replays": [{"name": r["name"], "attacker": r["attacker"], "defender": r["defender"],
                                 "choice": armies.choice_of(r["army"])} for r in self.index["replays"]],
                    "rosters": [{"townHall": t, **(has := armies.roster(t)), "suggested": armies.suggest(has)}
                                for t in range(1, HIGHEST + 1)]}

    def _keep(self, game):
        number = next(self.numbers)
        self.games[number] = game
        while len(self.games) > KEPT:
            self.games.popitem(last=False)
        with content.using(self.simulator.version):
            return {"id": number, "layout": game.layout(), **self._news(game, 0, 0)}

    @staticmethod
    def _news(game, frames, decisions):
        """What the client, which has that many frames and decisions, lacks."""
        return {"frames": game.frames[frames:], "decisions": game.decisions[decisions:], "taps": game.taps, "over": game.over}

    def start(self, town_hall, index, attacker, choice, mind, seed):
        village = self.villages(town_hall)[index]
        if mind == "policy":
            attack = self._learner(village, seed)
        else:
            with content.using(self.simulator.version):
                army = armies.army(attacker, choice)
            attack = Attack.on_village(self.simulator, village["base"], army, seed)
        return self._keep(Game(attack, self.minds[mind], village["name"]))

    def _learner(self, village, seed):
        from cocsim.rl.env import AttackEnv
        from cocsim.viewer.learner import LearnerAttack
        if village["base"]["town_hall"] != LEARNER_TOWN_HALL:
            raise ValueError("the trained policy only knows Town Hall %d" % LEARNER_TOWN_HALL)
        env = AttackEnv(self.simulator, [village])
        env.reset(options={"base": 0, "battle_seed": seed})
        return LearnerAttack(env)

    def watch(self, name):
        """A recorded battle, as it was fought, from shortly before its first tap."""
        attack = Attack.recorded(self.simulator, villages.load_replay(name))
        attack.session.step(max(min((t["sub"] for t in attack.script), default=0) - LEAD_SUBS, 0))
        return self._keep(Game(attack, None, name))

    def advance(self, number, until, frames, decisions):
        game = self.games[number]
        with game.lock:
            game.advance(until)
            return self._news(game, frames, decisions)

    def tap(self, number, kind, x, y):
        game = self.games[number]
        if not 0 < kind < len(game.attack.kinds):
            raise ValueError("no such action")
        with game.lock:
            return {"refused": game.tap(kind, x, y), "taps": game.taps}

    def fork(self, number, sub, mind):
        game = self.games[number]
        if mind == "policy" and not hasattr(game.attack, "env"):
            raise ValueError("the trained policy can only take over battles it started")
        with game.lock:
            twin = game.fork(sub, self.minds[mind], game.name)
            doc, at = twin.attack.session.replay(), twin.attack.session.sub
            cut = before(doc, at)
            if len(cut["cmd"]) < len(doc["cmd"]):
                attack = Attack.recorded(self.simulator, cut)
                attack.session.step(at)
                twin = game.branch(attack, at, at, self.minds[mind], game.name)
        return self._keep(twin)

    def replay(self, number):
        return self.games[number].replay()
