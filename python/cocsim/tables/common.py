"""What the table modules share: CSV cells as integers, rows of converted columns, and the ids of a table's entities.
A column table maps a record offset to (column, converter)."""
from cocsim import content

# tables without a GlobalID column that `content` does not number: the id is base + row
ROW_BASES = {"projectiles": 6_000_000, "building_classes": 7_000_000, "weapons": 49_000_000, "guardians": 107_000_000,
             "building_variants": 119_000_000}
UNIT_TABLES = ("characters", "heroes", "pets")
# how spawned troops are laid out
PATTERNS = {"Circle": 1, "SemiCircleBehind": 2, "SemiCircleInFront": 3, "InFront": 4, "Behind": 5, "ArcInFront": 6,
            "ArcBehind": 7, "LineAlong": 8, "LineAcross": 9}


def num(v, scale=1):
    """`scale` times the cell; TRUE is 1, and a blank, FALSE or text cell 0."""
    if v is None or v is False:
        return 0
    if v is True:
        return scale
    try:
        return int(v) * scale
    except (TypeError, ValueError):
        return 0


def hundredths(v):
    """Damage and hitpoints, in 1/100."""
    return num(v, 100)


def tile(v):
    """Hundredths of a tile as 1/512 tiles, rounded toward zero."""
    return int(num(v, 512) / 100)


def tile_down(v):
    """Hundredths of a tile as 1/512 tiles, rounded down."""
    return num(v, 512) // 100


def whole_tiles(v):
    """Tiles as 1/512 tiles."""
    return num(v, 512)


def percent(v):
    return min(max(num(v), 0), 100)


def or_100(v):
    return num(v) or 100


def at_least_1(v):
    return max(num(v), 1)


def level_index(v):
    """A 1-based level as an index; a blank cell is the first level."""
    return max(num(v), 1) - 1


def minus_1(v):
    """A 1-based level as an index; a blank cell is -1."""
    return num(v) - 1


def flag(v):
    return int(v is True)


def not_flag(v):
    return int(v is not True)


def is_set(v):
    return int(bool(v))


@content.per_version
def gids(table):
    """{entity name: id} of a table; shared, do not mutate."""
    if table in ROW_BASES:
        return {name: ROW_BASES[table] + i for i, name in enumerate(content.table(table))}
    return content.ids(table)


def gid_of(table):
    """Converter of a cell that names an entity of `table` to its id, 0 without one."""
    return lambda name: gids(table).get(name, 0)


def entities(table):
    """(id, level rows) of every entity."""
    rows = content.table(table)
    return [(gid, rows[name]) for name, gid in gids(table).items()]


def typed(convert, columns):
    """The column table of {offset: column} with one converter."""
    return {off: (col, convert) for off, col in columns.items()}


def scalars(row, columns):
    """{offset: value} of one row."""
    return {off: convert(row.get(col)) for off, (col, convert) in columns.items()}


def per_level(levels, columns):
    """{offset: [value of each level]}"""
    return {off: [convert(lv.get(col)) for lv in levels] for off, (col, convert) in columns.items()}


def spread(base, lists, step=1):
    """{base + step * i: [entry i of each level's list, 0 past its end]}"""
    return {base + step * i: [entries[i] if i < len(entries) else 0 for entries in lists]
            for i in range(max(map(len, lists), default=0))}
