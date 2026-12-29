"""The viewer's games: starting, playing, tapping and forking them. server.py is the HTTP side."""
import itertools
from collections import OrderedDict
from pathlib import Path

import cocsim
from cocsim import content
from cocsim.rl.army import KINDS
from cocsim.rl.baselines import RandomAttacker, ScriptedAttacker
from cocsim.rl.bases import load
from cocsim.rl.env import AttackEnv
from cocsim.viewer.game import Game

KEPT = 12       # games; older ones are forgotten
SPLITS = ("test", "train")


class Games:
    def __init__(self, checkpoint: Path | None = None):
        self.simulator = cocsim.Simulator()
        self.bases = {s: load(s) for s in SPLITS}
        self.minds = {"scripted": ScriptedAttacker(), "random": RandomAttacker(), "person": None}
        if checkpoint:
            from cocsim.rl.policy import PolicyAttacker
            self.minds = {"policy": PolicyAttacker.load(checkpoint, greedy=False), **self.minds}
        self.art = content.home() / "art" / self.simulator.version
        self.games, self.numbers = OrderedDict(), itertools.count(1)

    def menu(self):
        """{"bases": [{"split", "index", "name"}], "minds": [name]}"""
        return {"minds": list(self.minds),
                "bases": [{"split": s, "index": i, "name": b["name"]} for s in SPLITS for i, b in enumerate(self.bases[s])]}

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

    def start(self, split, index, mind, seed):
        env = AttackEnv(self.simulator, [self.bases[split][index]])
        env.reset(options={"base": 0, "battle_seed": seed})
        return self._keep(Game(env, self.minds[mind], env.base["name"]))

    def advance(self, number, until, frames, decisions):
        game = self.games[number]
        with game.lock:
            game.advance(until)
            return self._news(game, frames, decisions)

    def tap(self, number, kind, x, y):
        if not 0 < kind < len(KINDS):
            raise ValueError("no such action")
        game = self.games[number]
        with game.lock:
            return {"refused": game.tap(kind, x, y), "taps": game.taps}

    def fork(self, number, sub, mind):
        game = self.games[number]
        with game.lock:
            twin = game.fork(sub, self.minds[mind], game.name)
        return self._keep(twin)

    def replay(self, number):
        return self.games[number].replay()
