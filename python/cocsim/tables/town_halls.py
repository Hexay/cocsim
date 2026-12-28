"""Town Hall level rows: the scaling of troops that scale by Town Hall, and the number of each trap."""
from cocsim.content import table
from cocsim.tables.common import gids, num

GID_BASE = 14_000_000   # + the level's index
SCALE = 0x14C           # ScaleByTHPercent
TRAP_COUNTS = 0x780000  # + the trap's index


def scalar_rows():
    """{id: {offset: value}}"""
    out, counts = {}, {}
    for i, (first, *_) in enumerate(table("townhall_levels").values()):
        # a blank count cell keeps the previous Town Hall's
        counts.update({TRAP_COUNTS + gid % 1_000_000: num(first[name]) for name, gid in gids("traps").items()
                       if first.get(name) is not None})
        out[GID_BASE + i] = {SCALE: num(first.get("ScaleByTHPercent")), **counts}
    return out
