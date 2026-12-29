"""One battle being watched: it plays ahead of the viewer and can be taken over from any moment it has passed."""
import json
import threading

from cocsim import content
from cocsim.geometry import TILE, footprint
from cocsim.rl.army import KINDS, LABELS, WAIT, left
from cocsim.rl.env import pause
from cocsim.rl.features import targets

FRAME_SUBS = 8          # sub-steps between frames
SNAPSHOT_FRAMES = 10    # frames between the moments a fork starts from
TOP_PLACES = 60         # places of a kind worth drawing


class Game:
    """`env` is an AttackEnv that has been reset. `mind`: None for a person, else an attacker (rl/baselines.py)."""

    def __init__(self, env, mind, name):
        self.env, self.mind, self.name = env, mind, name
        self.lock = threading.Lock()
        self.frames, self.decisions, self.taps, self.snapshots = [], [], [], []
        self.next_choice = env.session.sub
        self._frame()

    @property
    def over(self):
        return self.env.seen["over"]

    def _frame(self):
        env, frames = self.env, self.frames
        env.look()
        if len(frames) % SNAPSHOT_FRAMES == 0:
            self.snapshots.append((env.session.sub, self.next_choice, env.fork()))
        seen = env.session.observe(reveal_all=True)
        frames.append({
            "sub": env.session.sub, "percent": seen["pct"], "stars": seen["stars"], "townHall": seen["town_hall"],
            "timeLeft": seen["time_left"], "over": seen["over"], "left": left(seen["army"], env.ids),
            "ready": [bool(k) for k in env.view["kinds"]], "hidden": seen["hidden"],
            "buildings": [[b[0], b[5], b[6], b[7]] for b in seen["buildings"]], "traps": [t[0] for t in seen["traps"]],
            "units": [[u[0], u[1], u[3], u[4], u[5], u[6], u[7], u[2], u[8]] for u in seen["units"]],
            "spells": [[s[0], s[1], s[3], s[4], s[5]] for s in seen["spells"]],
            "shots": [[s[0], s[2], s[3], s[1]] for s in seen["shots"]]})

    def _choose(self):
        env = self.env
        if hasattr(self.mind, "explain"):
            thought = self.mind.explain(env.view)
        else:
            thought = {"kinds": None, "wheres": [[] for _ in KINDS], "value": None}
        kind, token = self.mind.choose([env.view])[0].action
        places = [[[*env.encoder.spots[t].tolist(), p] for t, p in sorted(w, key=lambda tp: -tp[1])[:TOP_PLACES]]
                  for w in thought["wheres"]]
        sub, where = env.session.sub, env.encoder.spots[token].tolist() if targets(kind) else None
        refused = env.act(kind, token)
        self.decisions.append({"sub": sub, "kind": kind, "where": where, "kinds": thought["kinds"], "places": places,
                               "value": thought["value"], "score": env.score})
        if kind != WAIT and refused is None:
            self.taps.append({"sub": sub, "kind": kind, "where": where})
        self.next_choice = sub + pause(kind)

    def advance(self, until):
        """Plays to sub-step `until` or the end."""
        env = self.env
        while env.session.sub < until and not self.over:
            if self.mind and env.session.sub >= self.next_choice:
                env.look()
                env.score = env.seen["stars"] + env.seen["pct"] / 100
                self._choose()
            due = self.frames[-1]["sub"] + FRAME_SUBS
            stop = min(due, self.next_choice) if self.mind else due
            env.session.step(stop - env.session.sub)
            if env.session.sub >= due or env.session.sub < stop:
                self._frame()

    def tap(self, kind, x, y):
        """A person's action at the latest moment, in 1/512 tile; why it was refused, if it was."""
        _, method, *_ = KINDS[kind]
        where = [x, y] if targets(kind) else []
        refused = getattr(self.env.session, method)(self.env.ids[kind], *where) if method else None
        if refused is None and method:
            self.env.placed = True
            self.taps.append({"sub": self.env.session.sub, "kind": kind, "where": where or None})
        return refused

    def fork(self, sub, mind, name):
        """The same battle until sub-step `sub`, then `mind`'s."""
        at, next_choice, env = max((s for s in self.snapshots if s[0] <= sub), key=lambda s: s[0])
        twin = Game.__new__(Game)
        twin.env, twin.mind, twin.name, twin.lock = env.fork(), mind, name, threading.Lock()
        twin.frames = [f for f in self.frames if f["sub"] <= at]
        twin.snapshots = [s for s in self.snapshots if s[0] <= at]
        twin.decisions = [d for d in self.decisions if d["sub"] < at]
        twin.taps = [t for t in self.taps if t["sub"] < at]
        twin.next_choice = at if mind is not self.mind else next_choice
        twin.env.look()
        return twin

    def layout(self):
        """What does not change during the battle, for drawing."""
        base, ids = self.env.scenario["base"], self.env.encoder
        rows = []
        for i, b in enumerate(base["buildings"]):
            data = content.table("buildings")[b["name"]][0]
            w, h = footprint("buildings", b["name"])
            rows.append({"id": ids.first_id + i, "name": b["name"], "level": b["level"], "x": b["x"], "y": b["y"], "w": w, "h": h,
                         "class": _class(b["name"], data), "other": bool(b.get("alt_mode")),
                         "range": ids.stats[i][2] * 14, "air": ids.stats[i][0] > 0})
        traps = [{"name": t["name"], "level": t["level"], "x": t["x"], "y": t["y"], "w": footprint("traps", t["name"])[0]}
                 for t in base["traps"]]
        return {"name": self.name, "buildings": rows, "traps": traps, "kinds": LABELS,
                "ring": [[x * TILE, y * TILE] for x, y in filter(None, ids.ring)]}

    def replay(self):
        return json.dumps(self.env.session.replay())


def _class(name, row):
    if name in ("Wall", "Town Hall"):
        return name
    return {"Defense": "Defense", "Resource": "Resource", "Army": "Army"}.get(row.get("BuildingClass"), "Other")
