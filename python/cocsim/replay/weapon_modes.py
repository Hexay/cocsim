"""Buildings with a chosen weapon (Spell Tower)."""
from cocsim.replay.layout import SUFFIXES, layout_index


def weapon_modes(doc):
    """[[building's object id, weapon id]], None without any."""
    level = doc["level"]
    key = "attack_mode%s_weapon" % SUFFIXES[layout_index(level)]
    return [[b["id"], b[key]] for b in level.get("buildings") or [] if b.get(key)] or None
