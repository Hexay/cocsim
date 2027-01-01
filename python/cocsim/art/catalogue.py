"""Everything a battle can show, found through the game's own tables: {part's name: what builds it}.

A builder takes a parts.Part, fills it and returns its entry, or None when the files hold nothing for it."""
import csv
import functools

from cocsim import content
from cocsim.art.effects import effects
from cocsim.art.models import read_model, read_motion
from cocsim.art.states import FULL_CIRCLE
from cocsim.art.textures import read_texture
from cocsim.tables.common import gids
from cocsim.viewer.settings import STATION

BUILDINGS = "sc/buildings.sc"
UI = "sc/ui.sc"
# joined to nothing, the wall at x - 1, at y - 1, both; then the same for corners, which levels below 9 have none of
WALL_PIECES = ("", "_1", "_2", "_3", "_corner", "_corner_1", "_corner_2", "_corner_3")
WALL_CORNERS = {"end": "UseCustomCornerPiecesInEnds", "turn": "UseCustomCornerPiecesInTurns",
                "tee": "UseCustomCornerPiecesInTJunctions"}
ICONS = ("characters", "heroes", "spells", "pets", "character_items")
ACTIONS = ("walk", "idle", "attack", "die")
DIRECTIONS = 3                          # a sprite is drawn in, if its animation doesn't say; siege machines have 9
DETAIL = ".loda1.glb"                   # the middle of the game's three versions of a model
UNITS = ("characters", "heroes", "pets")
# at their first frame they rest; the others are for snoring, training, research or an open door, never in battle
RESTING = {"BOBs Hut", "Barracks", "Builders Hut", "Clan Castle", "Guardian Building", "Hero Hall",
           "Laboratory", "Pet House", "Squad Barracks"}
OTHER_BASE = "BB "                      # the Builder Base's


def animations(library) -> dict[str, dict[str, dict]]:
    """animations.csv: {animation: {action: its first row}}. Every animation has its own header."""
    out, columns, actions = {}, [], {}
    for row in csv.reader(library.get("csv/animations.csv").decode().splitlines()):
        if row and row[0]:
            actions = out.setdefault(row[0], {})
            columns = []
        elif not columns:
            columns = row
        elif len(row) > 1 and row[1] and row[1] != "String":
            actions.setdefault(row[1], {k: v for k, v in zip(columns, row) if k and v})
    return out


def _skins(library) -> dict[str, dict]:
    rows = list(csv.reader(library.get("logic/skins.csv").decode().splitlines()))
    return {row[0]: dict(zip(rows[0], row)) for row in rows[2:] if row and row[0]}


def _scale(row) -> float:
    return int(row.get("Scale") or 100) / 100


def _views(count) -> list[str]:
    """What the names of a sprite's directions end in."""
    return ["_%d" % (i + 1) for i in range(count)]


def _clips(animation, part) -> dict:
    """{action: {"clips": one per direction from up over the side to down, or a single one, "loop", "scale"}}"""
    out = {}
    for action in ACTIONS:
        row = (animation or {}).get(action, {})
        endings = _views(int(row.get("DirectionCount") or DIRECTIONS)) if row.get("HasDirections") == "TRUE" else [""]
        clips = [part.use(row.get("SWF"), row["ExportName"] + e) for e in endings] if row.get("ExportName") else [None]
        if None not in clips:
            out[action] = {"clips": clips, "loop": row.get("Looping") == "TRUE", "scale": _scale(row)}
    return out


def _standing(sprites, base, row, part):
    circle = sprites[0] in part.clips and len(part.clips[sprites[0]]["frames"]) in FULL_CIRCLE
    return {"sprites": sprites, "base": base, "turret": circle,
            "ruin": part.use(row["ExportNameDamagedSWF"] or row["SWF"] or BUILDINGS, row["ExportNameDamaged"])}


def _crafted(look, part):
    file = look["OverrideSWF"] or BUILDINGS
    return _standing([part.use(file, look["OverrideExportName"])], part.use(file, look["OverrideExportNameBase"]),
                     content.table("buildings")[STATION][0], part)


def _building(name, level, other, animations, part):
    row = content.table("buildings")[name][level - 1]
    file = row["SWF"] or BUILDINGS
    export = other and row["AlternateExportName"] or row["ExportName"]
    if not export:
        return None
    sprites = [part.use(file, export + j) for j in (WALL_PIECES if name == "Wall" else ("",))]
    if name in RESTING and sprites[0] in part.clips:
        part.clips[sprites[0]]["states"] = {"asleep": [0, 1]}
    out = _standing(sprites, part.use(file, row["ExportNameBase"]), row, part)
    if name == "Wall":
        out["corners"] = [c for c, column in WALL_CORNERS.items() if row.get(column) and sprites[-1] is not None]
    guard = _clips(animations.get(row["DefenderCharacter"]), part)
    if guard:
        out["guard"] = {"actions": guard, "count": row["DefenderCount"] or 1,
                        "up": (other and row["AltDefenderZ"] or row["DefenderZ"] or 0) / 100}
    return out


def _trap(name, level, other, part):
    row, side = content.table("traps")[name][level - 1], "Air" * other
    return {"set": part.use(row["SWF"], row["ExportName" + side]),
            "sprung": part.use(row["SWF"], row["ExportNameTriggered" + side])}


def _shot(name, part):
    row = content.table("projectiles")[name][0]
    count = (row["DirectionCount"] or 0) // 2       # of a full circle, whose left half is the right one mirrored
    views = [part.use(row["SWF"], (row["ExportName"] or "") + e) for e in _views(count) or [""]]
    height = row["BallisticHeight"] or 0
    return None if None in views else {
        "views": views, "up": (row["StartHeight"] or 0) / 100, "turns": bool(row["UseRotate"]), "scale": _scale(row),
        "arc": height / 100 if height or row["IsBallistic"] else None,
        "shadow": part.use(row["ShadowSWF"], row["ShadowExportName"])}


def _sprite_unit(animation, part):
    return {"actions": actions} if (actions := _clips(animation, part)) else None


def _model_unit(skin, animation, library, part):
    geometry = skin["Geometry"]
    detailed = geometry.replace(".glb", DETAIL)
    # all of them before reading any: build.files_of learns them from this
    shape, texture = part.file(detailed if detailed in library.names else geometry), part.file(skin["Texture"])
    moves = {a: part.file(animation[a]["SCW"]) for a in ACTIONS if animation.get(a, {}).get("SCW")}
    model, motions = read_model(shape), {}
    for action, move in moves.items():
        row, (rate, bones) = animation[action], read_motion(move, model)
        motions[action] = {"rate": rate, "start": int(row.get("LoopStartFrame", 0)), "bones": bones, "scale": _scale(row)}
    part.set_model(model, motions, read_texture(texture))
    return {}


def models(parts: dict) -> tuple[str, ...]:
    """The names of the parts that are 3D models."""
    return tuple(name for name, build in parts.items() if getattr(build, "func", None) is _model_unit)


def _look(row, first, skins, animations) -> tuple[str, dict | None] | None:
    """(name, skin or None) of what draws a level of a unit."""
    skin = skins.get(row.get("DefaultSkin") or first.get("DefaultSkin"))
    name = row.get("Animation") or first.get("Animation") or (skin or {}).get("Animation")
    moves = animations.get(name) or {}
    if skin and any(m.get("SCW") for m in moves.values()) and skin.get("Geometry"):
        return "%s-%s" % (skin["Name"], name), skin
    return (name, None) if any(m.get("SWF") for m in moves.values()) else None


def _units(library, animations) -> tuple[dict, dict]:
    parts, index, skins = {}, {}, _skins(library)
    for table in UNITS:
        ids = content.ids(table)
        for name, rows in content.table(table).items():
            looks = [_look(row, rows[0], skins, animations) for row in rows]
            for row, look in zip(rows, looks):
                if look and "units/" + look[0] not in parts:
                    moves = animations[row.get("Animation") or rows[0].get("Animation") or look[1]["Animation"]]
                    parts["units/" + look[0]] = functools.partial(_model_unit, look[1], moves, library) if look[1] \
                        else functools.partial(_sprite_unit, moves)
            if any(looks):
                index[ids[name]] = {"looks": [look and "units/" + look[0] for look in looks]}
    return parts, index


def _ground(part):
    sprite = part.use("sc/background_gamearea.sc", "Player_village_bg")
    # a mark on the middle of the map, in two pieces
    del part.clips[sprite]["frames"][0][3:], next(iter(part.shapes.values()))[-1]
    return {"sprite": sprite}


def _icon(file, export, part):
    sprite = part.use(file, export)
    return None if sprite is None else {"sprite": sprite}


def _icons() -> dict:
    out = {}
    for table in ICONS:
        for name, rows in content.table(table).items():
            for kind, column in ((table, "IconExportName"), ("ability", "AbilityIcon")):
                if rows[0].get(column):
                    out["icons/%s/%s" % (kind, name)] = functools.partial(_icon, rows[0].get("IconSWF") or UI, rows[0][column])
    return out


def catalogue(library, animations) -> tuple[dict, dict]:
    """The builders, and the units' index: {id: {"looks": [part of each level]}}."""
    parts = {}
    for name, rows in content.table("buildings").items():
        if name.startswith(OTHER_BASE):
            continue
        for level, row in enumerate(rows, 1):
            for other in (False, True) if row.get("AlternateExportName") or row.get("AltDefenderZ") else (False,):
                parts["buildings/%s-%d%s" % (name, level, "+" * other)] = \
                    functools.partial(_building, name, level, other, animations)
    for name, rows in content.table("seasonal_defense_archetypes").items():
        for level, look in enumerate(content.table("special_abilities")[rows[0]["SpecialAbility"]], 1):
            parts["buildings/%s-%d" % (name, level)] = functools.partial(_crafted, look)
    for name, rows in content.table("traps").items():
        if name.startswith(OTHER_BASE):
            continue
        for level, row in enumerate(rows, 1):
            for other in (False, True) if row.get("ExportNameAir") else (False,):
                parts["traps/%s-%d%s" % (name, level, "+" * other)] = functools.partial(_trap, name, level, other)
    units, index = _units(library, animations)
    # by source file: only a few are kept open
    parts |= dict(sorted(units.items(), key=lambda u: str(u[1].args)))
    for name, id in gids("projectiles").items():
        parts["shots/%d" % id] = functools.partial(_shot, name)
    parts |= _icons()
    parts["effects"] = effects
    parts["ground"] = _ground
    parts["scenery"] = lambda part: {"sprite": part.use("sc/background_player.sc", "Player_Background")}
    return parts, index
