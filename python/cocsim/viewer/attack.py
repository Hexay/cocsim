"""A battle as game.py plays it: any village, any army, and whoever attacks."""
import copy
import math

from cocsim import content
from cocsim.geometry import TILE, deploy_ring, deployable
from cocsim.replay.build import IDS, KINDS
from cocsim.replay.commands import CAST_SPELL, DEPLOY, HERO_ABILITY, HERO_DEPLOY, SURRENDER, tick
from cocsim.replay.split import army_of, base_of
from cocsim.viewer.armies import Kind, kinds, left, next_recalled

RING = 48               # deploy points around a village
THINK_SUBS = 31         # half a second
TAP_SUBS = 8
SPELL_SUBS = 186        # three seconds between the autopilot's spells
LINE = 9                # deploy points the autopilot spreads over
TAPS = {k[0] for k in KINDS.values()} | {SURRENDER}
METHODS = {DEPLOY: "deploy", HERO_DEPLOY: "hero", CAST_SPELL: "spell", HERO_ABILITY: "ability"}


class Attack:
    """`base` is a scenario base; its buildings are numbered from the first of the list unless they carry an "id".
    `script` is what a recorded attacker does, for game.py to do: [{"sub", "kind", "where"}]."""

    def __init__(self, session, base: dict, cards: list[Kind], script=()):
        self.session, self.base, self.kinds, self.script = session, base, cards, script
        self.ring = deploy_ring(deployable(base), RING)
        self.strength = [_strength(k) for k in cards]
        self.look()

    @classmethod
    def on_village(cls, simulator, base, army, seed):
        session = simulator.reset({"base": base, "army": army, "plan": {"seed": seed}})
        with content.using(simulator.version):
            return cls(session, base, kinds(army))

    @classmethod
    def recorded(cls, simulator, doc):
        """What no card stands for (recalled units, surrendering) stays in the battle's document and happens when it did."""
        with content.using(simulator.version):
            cards = kinds(army_of(doc))
            script, rest = _script(doc, cards)
            return cls(simulator.reset({**doc, "cmd": rest}), base_of(doc), cards, script)

    def look(self):
        self.seen = self.session.observe()

    def building_id(self, i: int) -> int:
        return self.base["buildings"][i].get("id", IDS["buildings"] + i)

    def fork(self):
        twin = copy.copy(self)
        twin.session = self.session.fork()
        return twin

    def left(self) -> list[int]:
        return left(self.kinds, self.seen)

    def ready(self) -> list[bool]:
        """Which kinds can be used now."""
        return [k.id in self.seen["abilities"] if k.method == "ability" else n > 0 for k, n in zip(self.kinds, self.left())]

    def act(self, kind: int, where) -> str | None:
        """Why the game refuses it, if it does."""
        card = self.kinds[kind]
        if card.method == "carried":
            return "carried"
        if card.method in ("deploy", "spell"):
            return getattr(self.session, card.method)(card.id, *where, castle=card.castle)
        if card.method == "redeploy":
            waiting = next_recalled(self.session.observe())
            return self.session.redeploy(waiting[0][0], *where, castle=bool(waiting[0][1])) if waiting else "army"
        return getattr(self.session, card.method)(card.id, *(where if card.method == "hero" else ()))

    def follow(self, until: int):
        """Does its script up to sub-step `until`."""
        for tap in self.script:
            if tap["sub"] < until:
                self.session.step(tap["sub"] - self.session.sub)
                self.act(tap["kind"], tap["where"])
        self.session.step(until - self.session.sub)

    def choose(self, mind) -> tuple[dict, str | None, int]:
        """Lets `mind` act: its decision, why the game refused it, and the sub-steps until its next."""
        self.look()
        kind, where = mind(self)
        refused = self.act(kind, where) if kind else None
        decision = {"kind": kind, "where": where, "kinds": None, "places": [[] for _ in self.kinds], "value": None}
        return decision, refused, TAP_SUBS if kind else THINK_SUBS


def _script(doc: dict, cards: list[Kind]) -> tuple[list[dict], list[dict]]:
    """The commands that are a card's, as taps, and the others."""
    at = {(k.method, k.id, k.castle): i for i, k in enumerate(cards)}
    out, rest = [], []
    for command in doc["cmd"]:
        method, c = METHODS.get(command["ct"]), command["c"]
        kind = at.get((method, c.get("d"), bool(c.get("a") or "dl" in c)))
        if kind:
            out.append({"sub": tick(command), "kind": kind, "where": [c["x"], c["y"]] if "x" in c else None})
        else:
            rest.append(command)
    return sorted(out, key=lambda t: t["sub"]), rest


def _strength(card: Kind) -> int:
    return (content.table(card.table)[card.name][0].get("Hitpoints") or 0) if card.method in ("deploy", "hero") else 0


def landing_line(attack: Attack) -> list[list[int]]:
    """Where the autopilot puts troops, in turn: along the side nearest the Town Hall, in 1/512 tile."""
    spots = [s for s in attack.ring if s]
    hall = next(b for b in attack.base["buildings"] if b["name"] == "Town Hall")
    nearest = min(range(len(spots)), key=lambda i: math.dist(spots[i], (hall["x"], hall["y"])))
    return [[round(v * TILE) for v in spots[(nearest + i - LINE // 2) % len(spots)]] for i in range(LINE)]


def autopilot(attack: Attack):
    """A plain attacker for any army: strong troops first, along the side nearest the Town Hall, then spells on its own
    troops. It makes battles worth watching; it does not learn or plan."""
    now, counts = attack.session.sub, attack.left()
    waiting = [i for i, n in enumerate(counts) if n > 0 and attack.kinds[i].method in ("deploy", "hero", "redeploy")]
    if waiting:
        return max(waiting, key=lambda i: attack.strength[i]), landing_line(attack)[now // TAP_SUBS % LINE]
    own = [u for u in attack.seen["units"] if u[7] == 0 and u[5] > 0]
    for i, ready in enumerate(attack.ready()):
        card = attack.kinds[i]
        if ready and card.method == "ability" and any(u[1] == card.id and u[5] < u[6] / 2 for u in own):
            return i, None
    spells = [i for i, n in enumerate(counts) if n > 0 and attack.kinds[i].method == "spell"]
    if spells and own and now % SPELL_SUBS < THINK_SUBS:
        return spells[0], [round(sum(u[axis] for u in own) / len(own)) for axis in (3, 4)]
    return 0, None


def before(doc: dict, sub: int) -> dict:
    """A recorded battle without its attacker's taps from sub-step `sub` on, for someone else to go on from there."""
    return {**doc, "cmd": [c for c in doc["cmd"] if tick(c) < sub or c["ct"] not in TAPS]}
