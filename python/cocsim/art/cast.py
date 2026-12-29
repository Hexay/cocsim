"""Which sprites a battle needs, found through the game's own tables.

`use(file, export)` is Pack.use: it returns the sprite's id, or None if the file has no such sprite."""
from cocsim import content
from cocsim.rl.army import KINDS
from cocsim.tables.common import gids

BUILDINGS = "sc/buildings.sc"
UI = "sc/ui.sc"
WALL_JOINS = ("", "_1", "_2", "_3")     # joined to nothing, the wall at x - 1, at y - 1, both
TURNS = 360                             # a clip with a frame per degree is a turret
EFFECTS = {
    "blast": "small_explosion_01", "smoke": "smoke02", "fire": "dragon_fire",
    "bolt1": "lightning_beam_1", "bolt2": "lightning_beam_2", "bolt3": "lightning_beam_3",
    "rageRing": "rage_rangeRing1", "rageSmoke": "rage_purpleSmoke", "rageDrop": "rage_bottleDrop",
    "boltDrop": "lightning2_bottleDrop",
}
ACTIONS = ("walk", "idle", "attack", "die")


def _actions(animation, use):
    """{action: {"clips": one per direction (up, side, down) or a single one, "loop"}}"""
    out = {}
    for action in ACTIONS:
        row = (animation or {}).get(action)
        if not row or "SWF" not in row or "ExportName" not in row:
            continue
        endings = ("_1", "_2", "_3") if row.get("HasDirections") == "TRUE" else ("",)
        clips = [use(row["SWF"], row["ExportName"] + e) for e in endings]
        if None not in clips:
            out[action] = {"clips": clips, "loop": row.get("Looping") == "TRUE"}
    return out


def _building(name, level, alternate, animations, use):
    row = content.table("buildings")[name][level - 1]
    file = row["SWF"] or BUILDINGS
    export = alternate and row["AlternateExportName"] or row["ExportName"]
    out = {"sprites": [use(file, export + j) for j in (WALL_JOINS if name == "Wall" else ("",))],
           "base": row["ExportNameBase"] and use(file, row["ExportNameBase"]),
           "ruin": row["ExportNameDamaged"] and use(row["ExportNameDamagedSWF"] or file, row["ExportNameDamaged"]),
           "turret": bool(row["AnimateTurret"])}
    guard = _actions(animations.get(row["DefenderCharacter"]), use)
    if guard:
        out["guard"] = {"actions": guard, "up": (alternate and row["AltDefenderZ"] or row["DefenderZ"] or 0) / 100}
    return out


def _shots(rows, use):
    table, ids, out = content.table("projectiles"), gids("projectiles"), {}
    for name in {r.get(k) for r in rows for k in ("Projectile", "AltProjectile")} - {None}:
        row = table[name][0]
        sprite = row["SWF"] and row["ExportName"] and use(row["SWF"], row["ExportName"])
        if sprite is not None and sprite != "":
            out[ids[name]] = {"sprite": sprite, "up": (row["StartHeight"] or 0) / 100, "turns": bool(row["UseRotate"])}
    return out


def _icon(table, name, ability, use):
    row = content.table(table)[name][0]
    return use(row["IconSWF"] or UI, row["AbilityIcon" if ability else "IconExportName"])


def gather(bases, animations, use):
    """The cast: buildings by "name/level" ("+" for the other mode), traps by "name/level", units by "id/level index",
    shots by id, effects and icons by name, the ground and what lies around it."""
    standing = {(b["name"], b["level"], bool(b.get("alt_mode"))) for base in bases for b in base["buildings"]}
    traps = {(t["name"], t["level"]) for base in bases for t in base["traps"]}
    buildings = {"%s/%d%s" % (n, lv, "+" * alt): _building(n, lv, alt, animations, use) for n, lv, alt in standing}

    names = [k[0] for k in KINDS if k[0] in content.table("characters")]
    trap_rows = [content.table("traps")[n][lv - 1] for n, lv in traps]
    names += [r[k] for r in trap_rows for k in ("SpawnedCharGround", "SpawnedCharAir") if r.get(k)]
    ids, units = content.ids("characters"), {}
    for name in dict.fromkeys(names):
        for i, row in enumerate(content.table("characters")[name]):
            units["%d/%d" % (ids[name], i)] = _actions(animations.get(row["Animation"]), use)

    shooters = [content.table("buildings")[n][lv - 1] for n, lv, _ in standing] + trap_rows
    shooters += [r for name in dict.fromkeys(names) for r in content.table("characters")[name]]
    icons = {label: _icon(table, name, method == "ability", use) for label, method, table, name, _ in KINDS if table}
    return {
        "buildings": buildings,
        "traps": {"%s/%d" % (n, lv): use(r["SWF"], r["ExportName"]) for (n, lv), r in zip(traps, trap_rows)},
        "units": units, "shots": _shots(shooters, use), "icons": icons,
        "effects": {k: use(BUILDINGS, v) for k, v in EFFECTS.items()},
        "ground": use("sc/background_gamearea.sc", "Player_village_bg"),
        "scenery": use("sc/background_player.sc", "Player_Background"),
    }
