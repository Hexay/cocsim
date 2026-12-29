"""The map in tiles, for code that chooses positions."""
import numpy as np

from cocsim import content
from cocsim.replay.hero_flags import DEFAULT_SIZE

MAP = 50        # tiles per side
TILE = 512      # position units per tile


def footprint(table, name):
    """(width, height) in tiles of a building, trap or hero flag."""
    if table == "hero_flags":
        return DEFAULT_SIZE
    row = content.table(table)[name][0]
    return row.get("Width") or 1, row.get("Height") or 1


def deployable(base):
    """[x, y] -> whether troops can be placed there at the start, for all the attacker can tell: a Hidden Tesla does not
    block. Later more tiles open, none close."""
    free = np.ones((MAP, MAP), bool)

    def block(row, w, h):
        free[max(row["x"] - 1, 0):row["x"] + w + 1, max(row["y"] - 1, 0):row["y"] + h + 1] = False
    for b in base["buildings"]:
        if not content.table("buildings")[b["name"]][0].get("Hidden"):
            block(b, *footprint("buildings", b["name"]))
    for h in base.get("heroes") or []:
        block(h, *footprint("hero_flags", h["hero"]))
    return free


def deploy_ring(free, count):
    """`count` points (x, y in tiles) around the base, clockwise: from the map's edge inwards, the last one before the
    first blocked tile."""
    out = []
    for angle in 2 * np.pi * np.arange(count) / count:
        way = np.array([np.cos(angle), np.sin(angle)])
        reach = (MAP / 2 - 0.5) / np.abs(way).max()
        spot = None
        for r in np.arange(reach, 0, -0.25):
            x, y = MAP / 2 + r * way
            if not free[int(x), int(y)]:
                break
            spot = x, y
        out.append(spot)
    return out
