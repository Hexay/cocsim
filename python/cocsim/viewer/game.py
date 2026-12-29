"""One battle being watched: it plays ahead of the viewer and can be taken over from any moment it has passed."""
import json
import threading

from cocsim import content
from cocsim.geometry import TILE, footprint
from cocsim.replay.build import IDS

FRAME_SUBS = 8          # sub-steps between frames
SNAPSHOT_FRAMES = 10    # frames between the moments a fork starts from
CLASSES = ("Defense", "Resource", "Army")
UNITS = ("characters", "heroes", "pets")


class Game:
    """`attack` is an Attack (attack.py). `mind`: None when a person attacks or the battle is a recorded one."""

    def __init__(self, attack, mind, name):
        self.attack, self.mind, self.name = attack, mind, name
        self.lock = threading.Lock()
        self.frames, self.decisions, self.snapshots = [], [], []
        self.taps = list(attack.script)
        self.next_choice = attack.session.sub
        self._frame()

    @property
    def over(self):
        return self.attack.seen["over"]

    def _frame(self):
        attack, frames = self.attack, self.frames
        attack.look()
        if len(frames) % SNAPSHOT_FRAMES == 0:
            self.snapshots.append((attack.session.sub, self.next_choice, attack.fork()))
        seen = attack.session.observe(reveal_all=True)
        frames.append({
            "sub": attack.session.sub, "percent": seen["pct"], "stars": seen["stars"], "townHall": seen["town_hall"],
            "timeLeft": seen["time_left"], "over": seen["over"], "left": attack.left(), "ready": attack.ready(),
            "hidden": seen["hidden"], "buildings": [[b[0], b[5], b[6], b[7], b[8]] for b in seen["buildings"]],
            "traps": [t[0] for t in attack.seen["traps"]],
            "units": [[u[0], u[1], u[3], u[4], u[5], u[6], u[7], u[2], u[8], u[9]] for u in seen["units"]],
            "spells": [[s[0], s[1], s[3], s[4], s[5], _radius(s[1], s[2])] for s in seen["spells"]],
            "shots": [[s[0], s[2], s[3], s[1]] for s in seen["shots"]]})

    def _choose(self):
        attack, sub = self.attack, self.attack.session.sub
        decision, refused, wait = attack.choose(self.mind)
        self.decisions.append({"sub": sub, **decision, "score": attack.seen["stars"] + attack.seen["pct"] / 100})
        if decision["kind"] and refused is None:
            self.taps.append({"sub": sub, "kind": decision["kind"], "where": decision["where"]})
        self.next_choice = sub + wait

    def advance(self, until):
        """Plays to sub-step `until` or the end."""
        session = self.attack.session
        while session.sub < until and not self.over:
            if self.mind and session.sub >= self.next_choice:
                self._choose()
            due = self.frames[-1]["sub"] + FRAME_SUBS
            stop = min(due, self.next_choice) if self.mind else due
            session.step(stop - session.sub)
            if session.sub >= due or session.sub < stop:
                self._frame()

    def tap(self, kind, x, y):
        """A person's action at the latest moment, in 1/512 tile; why it was refused, if it was."""
        where = None if self.attack.kinds[kind].method == "ability" else [x, y]
        refused = self.attack.act(kind, where)
        if refused is None:
            self.taps.append({"sub": self.attack.session.sub, "kind": kind, "where": where})
        return refused

    def fork(self, sub, mind, name):
        """The same battle until sub-step `sub`, then `mind`'s."""
        at, next_choice, attack = max((s for s in self.snapshots if s[0] <= sub), key=lambda s: s[0])
        return self.branch(attack.fork(), at, next_choice if mind is self.mind else at, mind, name)

    def branch(self, attack, at, next_choice, mind, name):
        """This game's past until sub-step `at`, going on as `attack`, which stands there."""
        twin = Game.__new__(Game)
        twin.attack, twin.mind, twin.name, twin.lock = attack, mind, name, threading.Lock()
        twin.frames = [f for f in self.frames if f["sub"] <= at]
        twin.snapshots = [s for s in self.snapshots if s[0] <= at]
        twin.decisions = [d for d in self.decisions if d["sub"] < at]
        twin.taps = [t for t in self.taps if t["sub"] < at]
        twin.next_choice = next_choice
        attack.look()
        return twin

    def layout(self):
        """What does not change during the battle, for drawing."""
        attack, base = self.attack, self.attack.base
        rows, ids = [], content.ids("buildings")
        for i, b in enumerate(base["buildings"]):
            levels = content.table("buildings")[b["name"]]
            w, h = footprint("buildings", b["name"])
            reach, air = _reach(levels[b["level"] - 1], b.get("alt_mode"))
            rows.append({"id": attack.building_id(i), "data": ids[b["name"]], "name": b["name"], "level": b["level"],
                         "x": b["x"], "y": b["y"], "w": w, "h": h, "class": _class(b["name"], levels[0]),
                         "other": bool(b.get("alt_mode")), "range": reach, "air": air})
        traps = [{"id": t.get("id", IDS["traps"] + i), "name": t["name"], "level": t["level"], "x": t["x"], "y": t["y"],
                  "w": footprint("traps", t["name"])[0]} for i, t in enumerate(base["traps"])]
        hall = next(b["level"] for b in base["buildings"] if b["name"] == "Town Hall")
        return {"name": self.name, "townHall": hall, "buildings": rows, "traps": traps,
                "kinds": [{"label": k.label, "method": k.method or "wait", "table": k.table, "name": k.name, "id": k.id,
                           "castle": k.castle} for k in attack.kinds],
                "flying": _flying(), "ring": [[x * TILE, y * TILE] for x, y in filter(None, attack.ring)]}

    def replay(self):
        return json.dumps(self.attack.session.replay())


def _radius(spell, level):
    """How far a spell reaches, in tiles."""
    return (content.table("spells")[content.names("spells")[spell]][level].get("Radius") or 0) / 100


def _reach(row, other):
    """Range in tiles, and whether it shoots at air."""
    pre = "Alt" if other and (row.get("AltAttackRange") or row.get("AltDPS")) else ""
    return (row.get(pre + "AttackRange") or 0) / 100, bool(row.get(pre + "AirTargets"))


def _flying():
    """The ids of everything that flies."""
    return [content.ids(t)[name] for t in UNITS for name, rows in content.table(t).items() if rows[0].get("IsFlying")]


def _class(name, row):
    if name in ("Wall", "Town Hall"):
        return name
    return row["BuildingClass"] if row.get("BuildingClass") in CLASSES else "Other"
