"""The sprites of spells and explosions. The game's list of what makes up an effect is not published: these are chosen by
name and eye."""
from typing import NamedTuple

from cocsim import content

FILES = ("sc/buildings.sc", "sc/vfx_spells.sc", "sc/vfx_character.sc", "sc/vfx_env.sc", "sc/ui.sc")
EFFECTS = {"smoke": "smoke02", "fire": "dragon_fire", "bolt1": "lightning_beam_1", "bolt2": "lightning_beam_2",
           "bolt3": "lightning_beam_3", "hit": "generic_hit_fx",
           "health": "health_bar", "health_defender": "health_bar_clan"} | {"debris%d" % i: "debris%d" % i for i in range(1, 9)}


class Spell(NamedTuple):
    drop: str | None = None         # the bottle falling
    ring: str | None = None         # the edge of its reach, drawn as wide as that is
    ground: str | None = None       # lies in the middle
    fill: str | None = None         # a glow as wide as its reach
    spread: tuple[str, ...] = ()    # rises all over it


SPELLS = {
    "Lightning": Spell("lightning2_bottleDrop"),
    "Healing": Spell("heal_bottleDrop", "spell_range_marker", spread=("HealSpell_lightbeam",)),
    "Rage": Spell("rage_bottleDrop", "rage_rangeRing1", spread=("rage_purpleSmoke",)),
    "Jump": Spell("jump_bottleDrop", "spell_range_marker", fill="jump_glowGreen"),
    "Freeze": Spell("freeze_bottleDrop", "freeze_range", fill="freeze_blue_glow"),
    "Clone": Spell("clone_bottleDrop", "clone_ring01", fill="clone_twirl01"),
    "Invisibility": Spell("invisibility_bottleDrop", "spell_range_marker_invisibility", spread=("InvisibilitySpell_lightbeam",)),
    "Recall": Spell("recall_bottleDrop", "recall_circle_ground", fill="recall_circle_top"),
    "Revive": Spell("fx_spell_revive_potionbottle", "fx_spell_revive_groundsymbol", spread=("fx_spell_revive_lightaura",)),
    "Totem Spell": Spell("vfx_spell_totem_drop", "vfx_spells_totem_ring"),
    "Poison": Spell("toxic_bottleDrop", "toxic_rangeRing1", spread=("toxic_cloud_varA", "toxic_skull")),
    "Earthquake": Spell("EarthQuake_bottleDrop", "earthquake_rangeRing1", "earthquake_crack_center"),
    "Haste": Spell("speedup_bottleDrop", "speedup_range_marker_2", spread=("speedup_circleLine_varA",)),
    "Skeleton Spell": Spell("skeleton_bottleDrop", ground="skeleton_deploy_dust_ring", fill="skeleton_red_glow"),
    "Bat Spell": Spell("bat_bottleDrop", ground="bat_deploy_dust_ring", fill="bat_red_glow"),
    "Overgrowth": Spell(None, "entangle_circle_radius_loop", spread=("entangle_green_smoke_01",)),
    "Ice Block": Spell("IceBlock_bottleDrop", "vfx_spell_IceBlock_StaticSurface", spread=("vfx_spell_iceblock_CloudA",)),
}


def _find(part, export):
    return next((id for file in FILES if (id := part.use(file, export)) is not None), None)


def effects(part):
    """{"named": {name: sprite}, "spells": {id: Spell's fields as sprites}}"""
    ids = content.ids("spells")
    return {"named": {name: _find(part, export) for name, export in EFFECTS.items()},
            "spells": {ids[name]: {"drop": _find(part, s.drop), "ring": _find(part, s.ring), "ground": _find(part, s.ground),
                                   "fill": _find(part, s.fill), "spread": [_find(part, e) for e in s.spread]}
                       for name, s in SPELLS.items()}}
