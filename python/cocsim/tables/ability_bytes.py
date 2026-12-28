"""Special ability level rows in the layout the simulator reads them in."""
import struct

from cocsim import content
from cocsim.tables import ability_row

# marks a reference by GlobalID, which the simulator replaces with the address of its own copy
REFERENCE = 0xFF << 48
ROW_ID_BASES = {"projectiles": 6_000_000, "building_classes": 7_000_000}


def _id(table, name):
    if table in ROW_ID_BASES:
        rows = list(content.table(table))
        return ROW_ID_BASES[table] + rows.index(name) if name in rows else None
    return content.ids(table).get(name)


def _reference(tables, name):
    """0 for a blank cell, else the first table's entity with that name."""
    if name is None:
        return 0
    found = (_id(t, name) for t in tables if t != "effect")
    return REFERENCE | next((g for g in found if g is not None), 0)


def row_bytes(levels, level):
    words, references, _, opaque = ability_row.row(levels, level)
    out = bytearray(ability_row.ROW_LEN)
    for offset, (width, value) in words.items():
        out[offset:offset + width] = (value & ((1 << (8 * width)) - 1)).to_bytes(width, "little")
    for offset, (tables, name) in references.items():
        struct.pack_into("<Q", out, offset, _reference(tables, name))
    for offset, width in opaque:
        if width == 8:
            struct.pack_into("<Q", out, offset, REFERENCE | offset)
    return bytes(out)


def ability_rows():
    """{"rows": {ability id: [row as hex, by level index]}}"""
    table = content.table("special_abilities")
    return {"rows": {str(gid): [row_bytes(table[name], i).hex() for i in range(len(table[name]))]
                     for gid, name in content.names("special_abilities").items()}}
