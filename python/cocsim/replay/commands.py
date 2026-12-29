"""The attacker's recorded commands as the simulator takes them. A command runs in the sub-step after its tick, hence the
`+ 1` on every time."""
from cocsim import content
from cocsim.replay.avatar import boosted_levels, lab_levels, troop_levels
from cocsim.replay.hero_kit import hero_levels
from cocsim.tables.ability_ids import ability_pairs
from cocsim.tables.common import PATTERNS

DEPLOY, HERO_DEPLOY, CAST_SPELL = 7962, 7731, 7495
HERO_ABILITY, UNIT_ABILITY = 7060, 7855
REVEAL, RECALL, PLACE_PORTAL, SURRENDER = 7080, 7760, 7840, 7625
SQUAD_IDS = 120_000_000
CHARACTER_CLASS = 4     # GlobalID // 1,000,000 of a troop


def tick(command):
    body = command["c"]
    return (body.get("base") or body)["t"]


def _of(doc, *types):
    return [c for c in doc.get("cmd") or [] if c["ct"] in types]


def slot_level(gid, level):
    """Level index of a castle slot: a super troop's counts from the lowest level it can be donated at."""
    name = content.names("characters").get(gid)
    licence = next((r[0] for r in content.table("super_licences").values() if r[0]["Replacement"] == name), None)
    if licence is None:
        return level
    return level + licence["MinOriginalLevel"] - max(content.table("characters")[name][0]["VisualLevel"] - 1, 0)


def _troops(units):
    return [(u, slot_level(u["id"], u["lvl"])) for u in units or [] if u["id"] // 1_000_000 == CHARACTER_CLASS]


def reveals(doc):
    """[[sub-step, command]]: hidden buildings ("bu"), traps ("tr") and the defending castle's units ("au")."""
    return [[tick(c) + 1, {**c["c"], "au": [{**u, "lvl": slot_level(u["id"], u["lvl"])} for u in c["c"].get("au") or []]}]
            for c in _of(doc, REVEAL)]


def abilities(doc):
    """[[sub-step, hero or siege machine id]] of the activated abilities."""
    return [[tick(c) + 1, c["c"]["d"]] for kind in (HERO_ABILITY, UNIT_ABILITY) for c in _of(doc, kind) if "d" in c["c"]]


def own_levels(doc):
    """[[id, level index]] of the attacker's heroes and troops without any boost, which copies and summons take."""
    labs = lab_levels(doc["attacker"])
    return ([[h["id"], h["cnt"]] for h in doc["attacker"].get("hero_upgrade") or []]
            + [[g, labs.get(n, 1) - 1] for g, n in content.names("characters").items()])


def defending_castle(doc):
    """[[troop id, level index]] of the defending Clan Castle."""
    return [[u["id"], lv] for u, lv in _troops(doc["defender"].get("alliance_units"))]


def attacking_castle(doc):
    """The attacker's castle troops, which a siege machine carries."""
    a = doc["attacker"]
    return {"units": [[u["id"], lv, u["cnt"]] for u, lv in _troops(a.get("alliance_units"))],
            "capacity": a.get("castle_total") or 0}


def _split(value, n):
    parts = str(value).split(";") if value is not None else [""] * n
    if len(parts) != n:
        raise ValueError("expected %d values, got %r" % (n, value))
    return parts


def _members(row):
    """(troop, count, distance, pattern, [delay ms]) of each kind of member in a squad's formation."""
    names = str(row["Characters"]).split(";")
    columns = [_split(row[c], len(names)) for c in ("Counts", "Distances", "SpawnPatterns", "SpawnDelays")]
    for name, count, dist, pattern, delays in zip(names, *columns):
        yield name, int(count), int(dist), pattern, [int(d) for d in delays.split(":")] if delays else [0]


def squads(doc):
    """[[squad's troop id, [[member id, level index, count, pattern, distance, [delay ms], [[ability id, level index]]]],
    squad id]] of the squads the attacker deploys."""
    labs, ids = troop_levels(doc), content.ids("characters")
    used = {c["c"]["d"] for c in _of(doc, DEPLOY)}
    rows, out = content.table("squads"), []
    for name, levels in content.table("characters").items():
        if ids.get(name) not in used or not levels[0].get("Squad"):
            continue
        squad = rows[levels[0]["Squad"]]
        own = squad[min(labs.get(name, 1), len(squad)) - 1]
        if own.get("MemberSpecialAbilities"):
            raise NotImplementedError("%s: members with abilities of their own" % name)
        given = ability_pairs(own, "SquadSpecialAbilities", "SquadSpecialAbilitiesLevel", content.ids("special_abilities"))
        members = [[ids[n], labs.get(n, 1) - 1, count, PATTERNS.get(pattern, 0), dist, delays, given]
                   for n, count, dist, pattern, delays in _members(squad[0])]
        out.append([ids[name], members, SQUAD_IDS + list(rows).index(levels[0]["Squad"])])
    return out


def deploys(doc):
    """[[sub-step, type, id, x, y, level]] of everything placed, in 1/512 tile. The type is negative for what comes from
    the Clan Castle, whose level is the donated one."""
    names = {DEPLOY: content.names("characters"), CAST_SPELL: content.names("spells")}
    a, characters = doc["attacker"], names[DEPLOY]
    sieges = {characters[u["id"]]: u["cnt"] + 1 for u in a.get("sieges_upgrades") or [] if u["id"] in characters}
    levels = {DEPLOY: {**sieges, **troop_levels(doc)}, CAST_SPELL: boosted_levels(doc, "spells")}
    heroes, castle = hero_levels(doc), {u["id"]: u["lvl"] for u in a.get("alliance_units") or []}
    out = []
    for command in _of(doc, DEPLOY, HERO_DEPLOY, CAST_SPELL):
        kind, c = command["ct"], command["c"]
        if kind == HERO_DEPLOY:
            level = heroes[c["d"]] + 1 if c["d"] in heroes else None
        elif kind == DEPLOY and c.get("a"):
            kind, level = -kind, castle[c["d"]] + 1 if c["d"] in castle else None
        elif "dl" in c:
            kind, level = -kind, c["dl"] + 1
        else:
            name = names[kind].get(c["d"])
            level = levels[kind].get(name, 1 if name else None)
        if level:
            out.append([tick(command) + 1, kind, c["d"], c["x"], c["y"], level])
    return out


def whole_army(doc):
    """A command for each kind of thing the attacker can place."""
    def command(kind, gid, **more):
        return {"ct": kind, "c": {"base": {"t": 0}, "d": gid, "x": 0, "y": 0, **more}}
    a = doc["attacker"]
    castle = a.get("alliance_units") or []
    return ([command(DEPLOY, u["id"]) for key in ("units", "sieges") for u in a.get(key) or []]
            + [command(CAST_SPELL, u["id"]) for u in a.get("spells") or []]
            + [command(HERO_DEPLOY, h) for h in a.get("home_village_hero_line_up") or []]
            + [command(DEPLOY, u["id"], a=True) if u["id"] // 1_000_000 == CHARACTER_CLASS
               else command(CAST_SPELL, u["id"], dl=u["lvl"]) for u in castle])


def redeploys(doc):
    """Recalled units placed again ([sub-step, type, list index, x, y, side]), then portals ([.., id, x, y, 0])."""
    return ([[tick(c) + 1, RECALL, c["c"].get("i", 0), c["c"]["x"], c["c"]["y"], int(bool(c["c"].get("a")))]
             for c in _of(doc, RECALL)]
            + [[tick(c) + 1, PLACE_PORTAL, c["c"]["d"], c["c"]["x"], c["c"]["y"], 0] for c in _of(doc, PLACE_PORTAL)])


def battle_log(doc, placed):
    """[[sub-step, kind, id, level index]] of what counts as deployed: troops 0, spells 1, castle spells 2, heroes 3,
    castle troops 4."""
    out = [[p[0], 0 if p[1] == DEPLOY else 1 if p[1] > 0 else 2, p[2], p[5] - 1] for p in placed
           if p[1] not in (HERO_DEPLOY, -DEPLOY)]
    out += [[tick(c) + 1, 3, c["c"]["d"], 0] for c in _of(doc, HERO_DEPLOY)]
    out += [[tick(c) + 1, 4, c["c"]["d"], 0] for c in _of(doc, DEPLOY) if c["c"].get("a")]
    return sorted(out)


def surrender(doc):
    """The sub-step the attacker surrenders in, or None."""
    return next((tick(c) + 1 for c in _of(doc, SURRENDER)), None)
