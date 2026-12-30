"""The viewer's games: starting, playing, tapping, changing and forking them. shelves.py has the villages and armies,
server.py the HTTP side."""
import itertools
from collections import OrderedDict
from pathlib import Path

import cocsim
from cocsim import content
from cocsim.viewer import armies, villages
from cocsim.viewer.art_download import ArtDownload
from cocsim.viewer.attack import Attack, autopilot, before
from cocsim.viewer.game import Game
from cocsim.viewer.shelves import Shelves

KEPT = 24               # games; the ones not used for longest are forgotten
LEARNER_TOWN_HALL = 9   # what rl/army.py is for
LEAD_SUBS = 90          # shown before a recorded battle's first tap
LONGEST = 20_000        # sub-steps, more than any battle has
MOST_TAPS = 1000


class Games:
    def __init__(self, checkpoint: Path | None = None):
        self.simulator = cocsim.Simulator()
        self.shelves = Shelves(self.simulator.version)
        self.minds = {"auto": autopilot, "person": None}
        if checkpoint:
            from cocsim.rl.policy import PolicyAttacker
            self.minds["policy"] = PolicyAttacker.load(checkpoint, greedy=False)
        self.art = content.home() / "art" / self.simulator.version
        self.art_download = ArtDownload(self.art)
        self.games, self.numbers = OrderedDict(), itertools.count(1)

    def menu(self):
        """{"minds": [name], ...Shelves.menu}. The policy attacks Town Hall 9 only, with an army of its own."""
        return {"minds": list(self.minds), **self.shelves.menu()}

    def save(self, shelf, name, value):
        self.shelves.save(shelf, name, value)
        return self.menu()

    def delete(self, shelf, name):
        self.shelves.delete(shelf, name)
        return self.menu()

    def _keep(self, game):
        number = next(self.numbers)
        self.games[number] = game
        while len(self.games) > KEPT:
            self.games.popitem(last=False)
        with content.using(self.simulator.version):
            return {"id": number, "layout": game.layout(), **self._news(game, 0, 0)}

    def _game(self, number) -> Game:
        self.games.move_to_end(number)
        return self.games[number]

    @staticmethod
    def _news(game, frames, decisions):
        """What the client, which has that many frames and decisions, lacks."""
        return {"frames": game.frames[frames:], "decisions": game.decisions[decisions:], "taps": game.taps, "over": game.over}

    def start(self, village, attacker, choice, mind, seed):
        """`village`: what Shelves.village takes."""
        village = self.shelves.village(village)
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
        return self.play(name, villages.load_replay(name))

    def play(self, name, doc):
        """A replay document, as `watch`."""
        attack = Attack.recorded(self.simulator, doc)
        attack.session.step(max(min((t["sub"] for t in attack.script), default=0) - LEAD_SUBS, 0))
        return self._keep(Game(attack, None, name))

    def advance(self, number, until, frames, decisions):
        game = self._game(number)
        with game.lock:
            game.advance(until)
            return self._news(game, frames, decisions)

    def tap(self, number, kind, x, y):
        game = self._game(number)
        if not 0 < kind < len(game.attack.kinds):
            raise ValueError("no such action")
        with game.lock:
            return {"refused": game.tap(kind, x, y), "taps": game.taps}

    def edit(self, number, taps):
        """A new game: the battle with `taps` [{"sub", "kind", "where"}] in place of its own. The first one is kept."""
        game = self._game(number)
        if len(taps) > MOST_TAPS:
            raise ValueError("too many taps")
        clean = [{"sub": int(t["sub"]), "kind": int(t["kind"]), "where": t["where"] and [int(v) for v in t["where"]]}
                 for t in taps]
        for tap in clean:
            if not 0 < tap["kind"] < len(game.attack.kinds):
                raise ValueError("no such action")
            if (tap["where"] is None) != (game.attack.kinds[tap["kind"]].method == "ability"):
                raise ValueError("a tap needs a place, an ability none")
        with game.lock:
            if game.mind:
                game.advance(LONGEST)       # what an attacker would still do is part of the battle
            twin = game.changed(clean)
        return self._keep(twin)

    def fork(self, number, sub, mind):
        game = self._game(number)
        if mind == "policy" and not hasattr(game.attack, "env"):
            raise ValueError("the trained policy can only take over battles it started")
        with game.lock:
            twin = game.fork(sub, self.minds[mind], game.name)
            doc, at = twin.attack.session.replay(), twin.attack.session.sub
            cut = before(doc, at)
            if len(cut["cmd"]) < len(doc["cmd"]):       # a surrender or recall still to come
                attack = Attack.recorded(self.simulator, cut)
                attack.follow(at)
                twin = game.branch(attack, at, at, self.minds[mind], game.name)
        return self._keep(twin)

    def replay(self, number):
        return self._game(number).replay()
