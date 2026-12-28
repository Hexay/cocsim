"""A scenario from a replay document, the inverse of build.py: a recorded battle to edit and play again."""
from cocsim import content
from cocsim.replay.avatar import mode_commands
from cocsim.replay.build import (
    AUTO_ABILITIES,
    CLIENT,
    CLIENT_LEVEL,
    CLIENT_ONE,
    FLAGS,
    GOLD,
    KINDS,
    PLACED,
    SUB_MS,
    UPGRADING,
    _castle_rows,
    _name,
)
from cocsim.replay.commands import DEPLOY, RECALL, REVEAL, SURRENDER, tick
from cocsim.replay.layout import flag_hero


def _cnt(rows, gid, default=None):
    return next((r["cnt"] for r in rows or [] if r["id"] == gid), default)


def _placed(rows, table):
    out, logic = [], content.table(table)
    for o in rows:
        r = {"name": _name(table, o["data"]), "level": o["lvl"] + 1, "x": o["x"], "y": o["y"], "id": o["id"]}
        client = {k: v for k, v in o.items() if (k.startswith(CLIENT) and v) or k in CLIENT_ONE
                  and not (table == "traps" and k in UPGRADING)}
        if "ammo" not in o and isinstance(r["name"], str) and logic[r["name"]][0].get("AmmoCount"):
            client["ammo"] = 0      # empty, where build.py would load it fully
        out.append({**r, **({"client": client} if client else {})})
    return out


def base_of(doc):
    level, dfn = doc["level"], doc["defender"]
    hidden = next((c["c"] for c in doc["cmd"] if c["ct"] == REVEAL), {"au": dfn.get("alliance_units")})
    heroes, modes = [], {m["id"]: m["cnt"] for m in dfn.get("hero_modes") or []}
    for f in level.get("heroFlags") or []:
        g = flag_hero(level, f)
        if not g:
            continue
        h = {"hero": _name("heroes", g), "level": _cnt(dfn.get("hero_upgrade"), g, 0) + 1, "x": f["x"], "y": f["y"],
             "flag": f["data"], "id": f["id"], "state": _cnt(dfn.get("hero_states"), g, 0),
             **({"mode": modes[g]} if g in modes else {})}
        heroes.append(h)
    layouts = [level.get(k) for k in ("active_layout", "war_layout", "war_base")]
    client = {k: level[k] for k in CLIENT_LEVEL if k in level} if level.get("guardian_manager") or any(layouts) else {}
    varied = any(b.get("building_variant") for b in level["buildings"])
    troops = {_name("characters", u["id"]): u["cnt"] + 1 for u in dfn.get("unit_upgrades") or []} if varied else {}
    return {**({"client": client} if client else {}), **({"troop_levels": troops} if troops else {}),
            "match_type": level["matchType"], "town_hall": dfn["town_hall_lvl"] + 1,
            "buildings": _placed(level["buildings"] + (hidden.get("bu") or []), "buildings"),
            "traps": [{**t, "visible": True} for t in _placed(level["traps"], "traps")]
            + _placed(hidden.get("tr") or [], "traps"),
            "heroes": heroes, "clan_castle": _castle_rows(hidden.get("au"))}


def _hero(a, g, modes):
    pets = dict(zip(a.get("pets", [])[::2], a.get("pets", [])[1::2]))
    items = [e["f"] for e in a.get("character_item_equipped_characters") or [] if e["s"] == g]
    h = {"hero": _name("heroes", g), "level": _cnt(a.get("hero_upgrade"), g, 0) + 1,
         "equipment": [{"name": _name("character_items", i), "level": _cnt(a.get("character_item_upgrades"), i, 0) + 1}
                       for i in items]}
    # a pet being upgraded (`upg_pet`) stays home
    if pets.get(g) and pets[g] != a.get("upg_pet"):
        h["pet"] = {"name": _name("pets", pets[g]), "level": _cnt(a.get("pet_upgrades"), pets[g], 0) + 1}
    return {**h, **({"mode": modes[g]} if g in modes else {})}


def army_of(doc):
    a = doc["attacker"]
    modes = {m["id"]: m.get("cnt") for m in a.get("hero_modes") or []}
    modes.update(mode_commands(doc["cmd"]))
    state = {h["id"]: h["cnt"] for h in a.get("hero_states") or []}

    def count(key, table, name):
        return [{name: _name(table, u["id"]), "count": u["cnt"]} for u in a.get(key) or [] if u["cnt"] > 0]

    def levels(key, table):
        return {_name(table, u["id"]): u["cnt"] + 1 for u in a.get(key) or []}
    return {"town_hall": a["town_hall_lvl"] + 1, "units": count("units", "characters", "unit"),
            "spells": count("spells", "spells", "spell"), "sieges": count("sieges", "characters", "unit"),
            "troop_levels": {**levels("unit_upgrades", "characters"), **levels("sieges_upgrades", "characters")},
            "spell_levels": levels("spell_upgrades", "spells"),
            "heroes": [_hero(a, g, modes) for g in a.get("home_village_hero_line_up") or [] if state.get(g, 0) > 1],
            "clan_castle": {"units": _castle_rows(a.get("alliance_units")), "capacity": a.get("castle_total") or 0},
            "gold": _cnt(a.get("resources"), GOLD, 0), "boosts": [f for f in FLAGS if a.get(f)],
            "auto_abilities": any((a.get("variables") or [])[AUTO_ABILITIES:AUTO_ABILITIES + 1])}


def plan_of(doc):
    cmds = [c for c in doc["cmd"] if c["ct"] in {k[0] for k in KINDS.values()} | {SURRENDER}]
    first = next(tick(c) for c in cmds if c["ct"] in PLACED)
    plan = {"seed": doc["timestamp"], "first_sub": first, **{"reveal_sub": tick(c) for c in doc["cmd"] if c["ct"] == REVEAL}}
    for c in cmds:
        b, t_ms = c["c"], (tick(c) - first) * SUB_MS
        if c["ct"] == SURRENDER:
            plan["surrender_ms"] = t_ms
            continue
        kind, (ct, key, table) = next((k, v) for k, v in KINDS.items() if v[0] == c["ct"])
        r = {"t_ms": t_ms}
        if key:
            r[key] = _name(table, b["d"])
        if ct in PLACED:
            r.update(x=round(b["x"] * 1000 / 512), y=round(b["y"] * 1000 / 512))
        if b.get("a") and ct == DEPLOY or "dl" in b:
            r["cc"] = True
        if ct == RECALL:
            r.update(index=b.get("i", 0), side=int(bool(b.get("a"))))
        plan.setdefault(kind, []).append(r)
    return plan


def to_scenario(doc):
    return {"base": base_of(doc), "army": army_of(doc), "plan": plan_of(doc)}
