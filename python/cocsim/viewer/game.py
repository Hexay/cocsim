"""One battle being watched: it plays ahead of the viewer, and can be taken over or changed from any moment it has passed."""
import json
import math
import threading

from cocsim import content
from cocsim.geometry import TILE
from cocsim.viewer.armies import next_recalled
from cocsim.viewer.layout import layout

FRAME_SUBS = 8          # sub-steps between frames
SHOT_SUBS = 2           # and between looks at the projectiles: an arrow can land before the next frame
SNAPSHOT_FRAMES = 10    # frames between the moments a fork starts from


class Game:
    """`attack` is an Attack (attack.py). `mind`: None when a person attacks or the battle is a recorded one. `taps` is all
    that was done, and what is still to be done: [{"sub", "kind", "where", "refused"}], `done` of them are over."""

    def __init__(self, attack, mind, name):
        self.attack, self.mind, self.name = attack, mind, name
        self.lock = threading.Lock()
        self.frames, self.decisions, self.snapshots, self.flown = [], [], [], []
        self.taps, self.done = [{**t, "refused": None} for t in attack.script], 0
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
            "hidden": seen["hidden"], "invisible": [r[0] for r in seen["buildings"] + seen["units"] if r[-1]],
            "buildings": [[b[0], b[5], b[6], b[7], b[8]] for b in seen["buildings"]],
            "traps": [t[0] for t in attack.seen["traps"]],
            "units": _units(u for u in seen["units"] if not u[10] and not u[11]),
            "away": _units(u for u in seen["units"] if u[11]), "recalled": _picture(seen),
            "spells": [[s[0], s[1], s[3], s[4], s[5], _radius(s[1], s[2])] for s in seen["spells"]],
            "shots": _placed(seen["shots"]), "flown": self.flown})
        self.flown = []

    def _choose(self):
        attack, sub = self.attack, self.attack.session.sub
        decision, refused, wait = attack.choose(self.mind)
        self.decisions.append({"sub": sub, **decision, "score": attack.seen["stars"] + attack.seen["pct"] / 100})
        if decision["kind"] and refused is None:
            self._did(decision["kind"], decision["where"])
        self.next_choice = sub + wait

    def _did(self, kind, where):
        self.taps.append({"sub": self.attack.session.sub, "kind": kind, "where": where, "refused": None})
        self.done = len(self.taps)

    def _follow(self):
        """Does the taps that are due; the sub-step of the next one, if any."""
        while self.done < len(self.taps):
            tap = self.taps[self.done]
            if tap["sub"] > self.attack.session.sub:
                return tap["sub"]
            tap["refused"] = self.attack.act(tap["kind"], tap["where"])
            self.done += 1
        return None

    def _play(self, stop):
        """Plays to sub-step `stop` or the end, looking at the projectiles on the way."""
        session, last = self.attack.session, self.frames[-1]["sub"]
        while session.sub < stop:
            # counted from the frame, so that stopping for a tap or a decision changes nothing
            count = min(SHOT_SUBS - (session.sub - last) % SHOT_SUBS, stop - session.sub)
            if session.step(count) < count:
                return
            since = session.sub - last
            if since < FRAME_SUBS and since % SHOT_SUBS == 0:
                self.flown.append([session.sub, _placed(session.shots())])

    def advance(self, until):
        """Plays to sub-step `until` or the end."""
        session = self.attack.session
        while session.sub < until and not self.over:
            if self.mind and session.sub >= self.next_choice:
                self._choose()
            due = self.frames[-1]["sub"] + FRAME_SUBS
            tap = self._follow()
            stop = min(due, self.next_choice if self.mind else due, due if tap is None else tap)
            self._play(stop)
            if session.sub >= due or session.sub < stop:
                self._frame()

    def tap(self, kind, x, y):
        """A person's action at the latest moment, in 1/512 tile; why it was refused, if it was."""
        where = None if self.attack.kinds[kind].method == "ability" else [x, y]
        refused = self.attack.act(kind, where)
        if refused is None:
            self._did(kind, where)
        return refused

    def changed(self, taps):
        """The same battle with other taps, played again from the last moment kept before the first difference."""
        taps = sorted(taps, key=lambda t: t["sub"])
        now = [[t[k] for k in ("sub", "kind", "where")] for t in self.taps]
        new = [[t[k] for k in ("sub", "kind", "where")] for t in taps]
        same = next((i for i, (a, b) in enumerate(zip(now, new)) if a != b), min(len(now), len(new)))
        differs = min((t[0] for t in now[same:same + 1] + new[same:same + 1]), default=self.attack.session.sub)
        twin = self.fork(max(differs, self.frames[0]["sub"]), None, self.name)
        twin.taps += [{**t, "refused": None} for t in taps[twin.done:]]
        return twin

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
        twin.taps = [dict(t) for t in self.taps if t["sub"] < at]
        twin.done, twin.flown = len(twin.taps), []
        twin.next_choice = next_choice
        attack.look()
        return twin

    def layout(self):
        """What does not change during the battle, for drawing."""
        attack = self.attack
        return {"name": self.name, **layout(attack.base),
                "kinds": [{"label": k.label, "method": k.method or "wait", "table": k.table, "name": k.name, "id": k.id,
                           "level": k.level, "castle": k.castle} for k in attack.kinds],
                "ring": [[x * TILE, y * TILE] for x, y in filter(None, attack.ring)]}

    def replay(self):
        return json.dumps(self.attack.session.replay())


def _units(rows):
    return [[u[0], u[1], u[3], u[4], u[5], u[6], u[7], u[2], u[8], u[9]] for u in rows]


def _picture(seen):
    """The icon of the first unit placed again next."""
    ids = [r[2] for r in next_recalled(seen)[:1]]
    data = next((u[1] for u in seen["units"] if u[0] in ids), None)
    return next((f"{t}/{content.names(t)[data]}" for t in ("characters", "heroes", "pets") if data in content.names(t)), None)


def _placed(shots):
    """[id, x, y, data, the aim's x and y, how much of the way is flown, whether it goes for something in the air]"""
    rows = []
    for id, data, x, y, from_x, from_y, aim_x, aim_y, air in shots:
        flown, left = math.dist((from_x, from_y), (x, y)), math.dist((x, y), (aim_x, aim_y))
        rows.append([id, x, y, data, aim_x, aim_y, round(flown / (flown + left), 3) if flown else 0, air])
    return rows


def _radius(spell, level):
    """How far a spell reaches, in tiles."""
    return (content.table("spells")[content.names("spells")[spell]][level].get("Radius") or 0) / 100
