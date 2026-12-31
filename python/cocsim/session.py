"""A battle played step by step: `Simulator.reset(battle)`, then `act`, `step` and `observe`. See docs/stepping.md."""
import json

from cocsim import _native
from cocsim.errors import Unsupported
from cocsim.replay.commands import CAST_SPELL, DEPLOY, HERO_ABILITY, HERO_DEPLOY, RECALL, SURRENDER, UNIT_ABILITY, tick
from cocsim.replay.inputs import session_input

TILE = 512      # position units per tile
HERO_CLASS = 28     # GlobalID // 1,000,000 of a hero
FIELDS = dict(_native.FIELDS)     # observation list -> its columns


class Session:
    """One battle in progress. Actions take GlobalIDs and positions in 1/512 tile, and run in the next sub-step. Each
    returns None, or why the game refuses it: "army", "tile", "start", "ability" or "over"."""

    def __init__(self, tables, doc, start, digest=False):
        self._doc = doc
        self._acts = []
        self._castle = {u["id"]: u["lvl"] for u in doc["attacker"].get("alliance_units") or []}
        self._native = self._call(tables.start, json.dumps(session_input(doc)), digest=digest)
        self.sub = 0
        self.step(start)

    @staticmethod
    def _call(f, *args, **kwargs):
        try:
            return f(*args, **kwargs)
        except RuntimeError as e:
            raise Unsupported(str(e)) from None

    def _act(self, command, kind, *args, **kwargs):
        refused = self._call(self._native.act, kind, *args, **kwargs)
        if refused is None:
            self._acts.append(command)
        return refused

    def _place(self, ct, kind, gid, x, y, **more):
        castle = more.get("a") or "dl" in more
        return self._act({"ct": ct, "c": {"base": {"t": self.sub}, "d": gid, "x": x, "y": y, **more}},
                         kind, gid, x, y, castle=castle)

    def deploy(self, unit, x, y, *, castle=False):
        return self._place(DEPLOY, "deploy", unit, x, y, a=castle)

    def spell(self, spell, x, y, *, castle=False):
        donated = {"dl": self._castle.get(spell, 0)} if castle else {}
        return self._place(CAST_SPELL, "spell", spell, x, y, **donated)

    def hero(self, hero, x, y):
        return self._place(HERO_DEPLOY, "hero", hero, x, y)

    def ability(self, gid):
        """Of a hero, or of every unit `gid` (a siege machine's self-destruct)."""
        if gid // 1_000_000 == HERO_CLASS:
            command = {"ct": HERO_ABILITY, "c": {"base": {"t": self.sub}, "d": gid}}
        else:
            command = {"ct": UNIT_ABILITY, "c": {"t": self.sub, "d": gid}}
        return self._act(command, "ability", gid)

    def redeploy(self, recalled, x, y, *, castle=False):
        """Places the units of a list in the observation's "recalled" again."""
        return self._act({"ct": RECALL, "c": {"base": {"t": self.sub}, "i": recalled, "x": x, "y": y, "a": castle}},
                         "redeploy", recalled, x, y, castle=castle)

    def surrender(self):
        return self._act({"ct": SURRENDER, "c": {"t": self.sub}}, "surrender")

    def step(self, n=1):
        """Plays up to `n` sub-steps of 16 ms, fewer when the battle ends, and returns how many."""
        played = self._call(self._native.step, n)
        self.sub += played
        return played

    def observe(self, *, reveal_all=False):
        """What the attacker sees, as a dict of rows (`FIELDS`); `reveal_all` adds what the game hides."""
        return json.loads(self._call(self._native.observe, reveal_all))

    def shots(self):
        """Only the projectiles of `observe`: fast ones come and go within a few sub-steps."""
        return json.loads(self._call(self._native.shots))

    def fork(self):
        """An independent copy that can go another way."""
        twin = object.__new__(Session)
        twin.__dict__.update(self.__dict__, _acts=list(self._acts), _native=self._call(self._native.fork))
        return twin

    def replay(self):
        """The battle so far as a replay document that `Simulator.run` plays the same."""
        return {**self._doc, "cmd": sorted([*self._doc["cmd"], *self._acts], key=tick)}

    def summary(self):
        """The simulator's whole answer so far, as in `Result.raw`."""
        return json.loads(self._call(self._native.summary))
