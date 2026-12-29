"""The agent's fixed Town Hall 9 army and the kinds of action it allows."""
from cocsim import content

ARMY = {
    "town_hall": 9,
    "units": [{"unit": "Dragon", "count": 10}, {"unit": "Balloon", "count": 4}],
    "spells": [{"spell": "Lightning", "count": 5}, {"spell": "Rage", "count": 2}],
    "troop_levels": {"Dragon": 4, "Balloon": 6},
    "spell_levels": {"Lightning": 6, "Rage": 5},
    "heroes": [{"hero": "Barbarian King", "level": 30}, {"hero": "Archer Queen", "level": 30}],
}

WAIT = 0
# (label, session method, table, name, count); a kind's index is its number in the policy
KINDS = [
    ("wait", None, None, None, 0),
    ("Dragon", "deploy", "characters", "Dragon", 10),
    ("Balloon", "deploy", "characters", "Balloon", 4),
    ("King", "hero", "heroes", "Barbarian King", 1),
    ("Queen", "hero", "heroes", "Archer Queen", 1),
    ("Lightning", "spell", "spells", "Lightning", 5),
    ("Rage", "spell", "spells", "Rage", 2),
    ("King ability", "ability", "heroes", "Barbarian King", 1),
    ("Queen ability", "ability", "heroes", "Archer Queen", 1),
]
LABELS = [k[0] for k in KINDS]
RING_KINDS = [i for i, k in enumerate(KINDS) if k[1] in ("deploy", "hero")]
SPELL_KINDS = [i for i, k in enumerate(KINDS) if k[1] == "spell"]
ABILITY_KINDS = [i for i, k in enumerate(KINDS) if k[1] == "ability"]


def gids():
    """The GlobalID of each kind, 0 for waiting."""
    return [content.ids(k[2])[k[3]] if k[2] else 0 for k in KINDS]


def left(army, ids):
    """How many of each kind are still to be placed, from an observation's "army"."""
    counts = {**dict(army["units"]), **dict(army["spells"]), **{h: 1 for h in army["heroes"]}}
    return [counts.get(g, 0) if i in RING_KINDS or i in SPELL_KINDS else 0 for i, g in enumerate(ids)]
