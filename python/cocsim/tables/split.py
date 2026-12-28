"""Characters that split into others and merge back (Meteor Golem)."""
from cocsim.content import table
from cocsim.tables.common import entities, gids

SPLITS_BACK = 0x80C     # the SecondaryTroop merges back into this character
MERGE_GID, MERGE_RADIUS = 0x814, 0x430


def scalar_rows():
    """{id: {offset: value}} of the characters with a SecondaryTroop or a MergeToCharacter."""
    chars, ids, out = table("characters"), gids("characters"), {}
    for gid, (first, *_) in entities("characters"):
        second, merged, row = first.get("SecondaryTroop"), first.get("MergeToCharacter"), {}
        if second in chars:
            row[SPLITS_BACK] = int(ids.get(chars[second][0].get("MergeToCharacter")) == gid)
        if merged in chars:
            row.update({MERGE_GID: ids[merged], MERGE_RADIUS: (first.get("MergeSearchRadius") or 0) * 512 // 100})
        if row:
            out[gid] = row
    return out
