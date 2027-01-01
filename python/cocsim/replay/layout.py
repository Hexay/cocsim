"""Which of the village's saved layouts a battle is fought on."""
# layout index -> the suffix of its keys in a building
SUFFIXES = ("", "_war", "2", "3", "4", "5", "_chal", "_arrw", "8", "9", "10", "11", "_leg", "_legb")
WAR_TYPES = (5, 7)
MODE = {"buildings": "attack_mode", "traps": "air_mode"}     # the key of a second mode, before the suffix


def active_layout(level):
    """The layout whose hero stands on a flag."""
    return max(0, level.get("active_layout") or 0)


def layout_index(level):
    """The layout attack modes, weapons and crafted defenses are read from."""
    if (level.get("matchType") or 0) not in WAR_TYPES:
        return active_layout(level)
    return max(0, level.get("war_layout", 1 if level.get("war_base") else active_layout(level)))


def flag_hero(level, flag):
    return flag.get("m_defendingHero_%d" % active_layout(level))
