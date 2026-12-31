"""Building a village: what a Town Hall may have, whether a village can stand, and one to start from."""
import copy
import itertools

from cocsim import content
from cocsim.geometry import MAP, footprint
from cocsim.replay.build import WAR
from cocsim.viewer import guards, settings
from cocsim.viewer.layout import described

HIGHEST = 19
EDGE = 3                # tiles around the map without buildings
TABLES = {"buildings": "name", "traps": "name", "heroes": "hero"}
OTHER_VILLAGE = "BB "
WALL, HALL = "Wall", "Town Hall"
STATION_SINCE = 11      # Town Hall with a Crafting Station, as in recorded battles; the tables say 17 and 19
ABSORBED = {"Eagle Artillery": 17}      # Town Hall that takes it in; no table says so
FLAG = "hero_flags"
PLAIN = {"cone": None, "turn": settings.TURN, "weapons": [], "crafted": []}
EVENT = ("FreezeBomb", "ShrinkTrap")     # traps few villages have
CORE = 9                # buildings inside the first ring of a starting village
ORDER = ("Town Hall", "Defense", "Resource", "Army", "Other")


def _allowed(town_hall: int) -> dict[str, int]:
    """How many of each building and trap. A merged building uses up those it is made of."""
    counts: dict[str, int] = {}
    for level, rows in content.table("townhall_levels").items():
        if int(level) <= town_hall:
            counts.update({n: c for n, c in rows[0].items() if isinstance(c, int)})
    for name, rows in content.table("buildings").items():
        for part in str(rows[0].get("MergeRequirement") or "").split(";"):
            made_of = part.split(":")[0]
            if made_of in counts:
                counts[made_of] -= counts.get(name) or 0
    counts.update({n: 0 for n, level in ABSORBED.items() if town_hall >= level})
    return {**counts, HALL: 1, settings.STATION: int(town_hall >= STATION_SINCE)}


def _top(table: str, name: str, town_hall: int) -> int:
    """The highest level a Town Hall allows, 0 for what belongs to none."""
    if name == settings.STATION:
        return int(town_hall >= STATION_SINCE)
    column = "RequiredTownHallLevel" if table == "heroes" else "TownHallLevel"
    return sum((r.get(column) or HIGHEST + 1) <= town_hall for r in content.table(table)[name])


@content.per_version
def things(town_hall: int) -> list[dict]:
    """[{"table", "count", "top", "otherRange", "fresh": settings of a new one, ...settings.options, ...layout.described}]: how
    many of each thing a Town Hall allows and up to which level. The count is 0 for what it doesn't have; an imported
    village may. Shared, do not mutate."""
    allowed, out = _allowed(town_hall), []

    def add(table, name, count, top):
        count, top = (count, top) if count > 0 and top else (0, len(content.table(table)[name]))
        other = described(table, name, top, True)["range"]
        more = {**settings.options(name), "fresh": settings.fresh(name)} if table == "buildings" else {**PLAIN, "fresh": {}}
        out.append({"table": table, "count": count, "top": top, "otherRange": other, **more, **described(table, name, top)})
    for table in ("buildings", "traps"):
        for name in content.table(table):
            if not name.startswith(OTHER_VILLAGE):
                add(table, name, allowed.get(name) or 0, _top(table, name, town_hall))
    # cocsim can't play a defending hero its Town Hall weakens
    whole = content.table("townhall_levels")[str(town_hall)][0]["ScaleByTHPercent"] == 100
    for name in content.table("heroes"):
        if not name.startswith(OTHER_VILLAGE):
            add("heroes", name, int(whole), _top("heroes", name, town_hall))
    return sorted(out, key=lambda t: ORDER.index(t["class"]) if t["class"] in ORDER else len(ORDER))


def _tiles(table: str, row: dict):
    w, h = footprint(FLAG if table == "heroes" else table, row[TABLES[table]])
    return itertools.product(range(row["x"], row["x"] + w), range(row["y"], row["y"] + h))


def check(base: dict) -> dict:
    """`base`, or a ValueError that says why it can't stand."""
    taken: dict[tuple[int, int], str] = {}
    for table, key in TABLES.items():
        for row in base.get(table) or []:
            name = row[key]
            if name not in content.table(table):
                raise ValueError("there is no %s" % name)
            if not 1 <= row["level"] <= len(content.table(table)[name]):
                raise ValueError("%s has no level %s" % (name, row["level"]))
            if table == "buildings":
                settings.check(row)
            for tile in _tiles(table, row):
                if not all(0 < v < MAP - 1 for v in tile):
                    raise ValueError("%s is off the map" % name)
                if tile in taken:
                    raise ValueError("%s stands on %s" % (name, taken[tile]))
                taken[tile] = name
    if sum(b["name"] == HALL for b in base["buildings"]) != 1:
        raise ValueError("a village needs one Town Hall")
    guards.check(base)
    return base


def empty(town_hall: int) -> dict:
    return {"town_hall": town_hall, "match_type": WAR, "traps": [], "heroes": [],
            "buildings": [{"name": HALL, "level": town_hall, "x": 23, "y": 23}]}


def starter(town_hall: int) -> dict:
    return copy.deepcopy(_starter(town_hall))


@content.per_version
def _starter(town_hall: int) -> dict:
    """A whole village with everything a Town Hall has: the Town Hall and strongest defenses in the middle, walls in rings."""
    base, spots = empty(town_hall) | {"buildings": []}, _from_the_middle()
    taken: set[tuple[int, int]] = set()

    def put(thing, gap):
        w, h = thing["w"], thing["h"]
        for x, y in spots:
            around = itertools.product(range(x - gap, x + w + gap), range(y - gap, y + h + gap))
            if x + w <= MAP - EDGE and y + h <= MAP - EDGE and taken.isdisjoint(around):
                taken.update(itertools.product(range(x, x + w), range(y, y + h)))
                base[thing["table"]].append({TABLES[thing["table"]]: thing["name"], "level": thing["top"], "x": x, "y": y,
                                             **thing["fresh"]})
                return

    def ring(count):
        """Walls around all there is, if there are enough; how many are left."""
        xs, ys = zip(*taken)
        x0, x1, y0, y1 = min(xs) - 1, max(xs) + 1, min(ys) - 1, max(ys) + 1
        tiles = [t for t in itertools.product(range(x0, x1 + 1), range(y0, y1 + 1)) if t[0] in (x0, x1) or t[1] in (y0, y1)]
        if len(tiles) > count or not all(EDGE <= v < MAP - EDGE for t in tiles for v in t):
            return count
        taken.update(tiles)
        base["buildings"] += [{"name": WALL, "level": wall["top"], "x": x, "y": y} for x, y in tiles]
        return count - len(tiles)

    listed = [t for t in things(town_hall) if t["count"] and t["name"] not in EVENT]
    wall = next((t for t in listed if t["name"] == WALL), {"count": 0, "top": 1})
    rows = [t for t in listed if t["name"] != WALL and t["table"] == "buildings"]
    # one of each in turn, so that no corner has all of a kind
    each = [t for turn in range(max(t["count"] for t in rows)) for t in rows if t["count"] > turn]
    core = sorted((t for t in each if t["class"] in ORDER[:2]), key=lambda t: (t["class"] != HALL, -_since(t["name"])))
    left = wall["count"]
    for group in (core[:CORE], core[CORE:]):
        for thing in group:
            put(thing, 0 if town_hall > 8 else 1)
        if group:
            left = ring(left)
    for thing in [t for t in each if t["class"] not in ORDER[:2]] + [t for t in listed if t["table"] == "heroes"]:
        put(thing, 0)
    for thing in listed:
        for _ in range(thing["count"] if thing["table"] == "traps" else 0):
            put(thing, 0)
    return base


def _since(name: str) -> int:
    """The Town Hall a building comes with: later ones are stronger."""
    return content.table("buildings")[name][0]["TownHallLevel"]


def _from_the_middle() -> list[tuple[int, int]]:
    middle = MAP / 2 - 1.5
    tiles = itertools.product(range(EDGE, MAP - EDGE), repeat=2)
    return sorted(tiles, key=lambda t: max(abs(t[0] - middle), abs(t[1] - middle)))
