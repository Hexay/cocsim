"""Which of the game's sounds a battle needs. The game's list of what plays when is not published: these are by file name.

A name stands for all its takes: new_barb_atk is new_barb_atk_01, _02 and _03, of which one plays."""
import re
from pathlib import Path

from cocsim import content
from cocsim.art.files import write_whole

EVENTS = {"destroyed": "building_destroyed", "star1": "clash_get_first_star", "star2": "clash_get_second_star",
          "star3": "clash_get_third_star", "hit": "generic_hit"}
SPELLS = {
    "Lightning": "bottle_break_04_lightning", "Healing": "bottle_heal_magic", "Rage": "bottle_rage_magic",
    "Jump": "bottle_jump_spell",
    "Freeze": "freeze_spell", "Clone": "copy_spell_deploy", "Invisibility": "invis_spell", "Recall": "recall_spell",
    "Revive": "Spell_Revive_Deploy", "Totem Spell": "spell_totemtower_deploy", "Poison": "vial_poison_hit_gound",
    "Earthquake": "vial_earthquake_hit_gound", "Haste": "vial_speed_hit_gound", "Skeleton Spell": "graveyard_spell",
    "Bat Spell": "clashbat_spell", "Overgrowth": "overgrowth_spell", "Ice Block": "Spell_de_IceBlock_Activate",
}
# name: its sounds on arriving, attacking and dying
UNITS = {
    "Barbarian": ("barb_deploy", "new_barb_atk", "barbarian_death"),
    "Archer": ("archer_deploy", "new_archer_atk", "archer_death"),
    "Giant": ("giant_deploy", "giant_attack", "giant_death"),
    "Goblin": ("goblin_deploy", "gob_attack", "goblin_death"),
    "Wall Breaker": (None, "wall_breaker_attack", "wall_breaker_die"),
    "Balloon": ("balloon_deploy", "balloon_hit", "balloon_die"),
    "Wizard": ("mage_deploy", "mage_attack", "wizard_die"), "Healer": ("healer_deploy", "healer_attack", "healer_die"),
    "Dragon": ("dragon_deploy", "dragon_attack", "dragon_die"), "PEKKA": ("deploy_pekka", "pekka_attack", "pekka_death"),
    "Baby Dragon": ("babydragon_deploy", "baby_dragon_atk", "baby_dragon_death"),
    "Miner": ("miner_dig_oneshot", "miner_atk_clash", "miner_death"),
    "Electro Dragon": ("electro_dragon_sfx_dep", "electro_dragon_sfx_atk", "dragon_die"),
    "Yeti": ("yeti_dep", "yeti_atk", "yeti_die"), "Yetimite": ("yetimite_dep", "yetimite_hit", "yetimite_die"),
    "Dragon Rider": ("dragon_rider_dep", "dragon_rider_atk", "dragon_rider_die"),
    "Electro Titan": ("elektro_titan_dep", "elektro_titan_atk", "elektro_titan_die"),
    "Root Rider": ("root_rider_dep", "root_rider_atk", "root_rider_die"),
    "Thrower": ("Troop_Thrower_Deploy", "Troop_Thrower_Attack", "Troop_Thrower_Die"),
    "Meteor Golem": ("Troop_MeteorGolem_Deploy", "Troop_MeteorGolem_ThrowAttack", "Troop_MeteorGolem_Die"),
    "Minion": ("garg_deploy", "garg_attack", "garg_die"), "Hog Rider": ("boarrider_deploy", "boarrider_attack", "boarrider_die"),
    "Valkyrie": ("warriorgirldeploy", "warriorgirlattack", "warriorgirl_die"),
    "Golem": ("stone_golem_deploy", "stone_golem_attack", "stone_golem_death"),
    "Golemite": (None, "stone_golem_attack", "stone_golem_death"), "Witch": ("witch_deploy", "summon_attack", "witch_die"),
    "Skeleton": ("deploy_skeleton", "summon_attack", "summon_die"), "Lava Hound": (None, None, "lp_death"),
    "Bowler": ("rock_troll_dep", "rock_troll_throw", None), "Ice Golem": ("ice_golem_deploy", "ice_golem_atk", None),
    "Headhunter": ("headhunter_dep", "headhunter_atk", "headhunter_die"),
    "Apprentice Warden": ("apprentice_warden_deploy", "apprentice_warden_attack", "apprentice_warden_death"),
    "Druid": ("druid_bear_deploy", "druid_bear_attack", "druid_bear_die"),
    "Furnace": ("Troop_Furnace_Deploy", "Troop_Furnace_FireSpirit_Attack", "Troop_Furnace_Die"),
    "Super Barbarian": ("super_barb_deploy", "new_barb_atk", "barbarian_death"),
    "Super Archer": ("archer_deploy", "blast_bow_atk", "archer_death"),
    "Super Giant": ("super_giant_deploy", "giant_attack", "giant_death"),
    "Sneaky Goblin": ("super_gob_deploy", "gob_attack", "goblin_death"),
    "Super Wall Breaker": (None, "wall_breaker_attack", "wall_breaker_die"),
    "Rocket Balloon": ("hasty_balloon_dep", "balloon_hit", "balloon_die"),
    "Super Wizard": ("super_wizard_dep", "super_wizard_atk", "wizard_die"),
    "Super Dragon": ("clash_fire_dragon_dep", "clash_fire_dragon_atk", "dragon_die"),
    "Inferno Dragon": ("infdragon_deploy", None, "infdragon_die"),
    "Super Miner": ("miner_dig_oneshot", "superminer_drill", "miner_death"),
    "Super Yeti": ("Troop_SuperYeti_Deploy", "Troop_SuperYeti_Attack", "Troop_SuperYeti_Die"),
    "Super Minion": ("super_minion_dep", "super_minion_atk", "garg_die"),
    "Super Hog Rider": ("super_hog_rider_deploy", "super_hogrider_atk", "super_hogrider_die"),
    "Super Valkyrie": ("super_valk_deploy", "super_valk_atk", "warriorgirl_die"),
    "Super Witch": ("super_witch_deploy", "super_witch_atk", "super_witch_die"),
    "Ice Hound": ("ice_hound_deploy", "ice_hound_atk", "ice_hound_die"),
    "Super Bowler": ("super_bowler_dep", "sup_troll_atk", None),
    "Wall Wrecker": ("siege_ram_deploy", None, None), "Battle Blimp": ("siege_balloon_dep", None, "balloon_die"),
    "Stone Slammer": ("siege_balloon_dep", None, "balloon_die"), "Siege Barracks": ("sb_deploy", None, None),
    "Log Launcher": ("log_siege_deploy", "log_siege_atk", None), "Flame Flinger": (None, "fire_siege_fire", None),
    "Battle Drill": ("battle_drill_deploy", "battle_drill_atk", None),
    "Ruin Witch": ("sfx_tro_ruinwitch_deploy", "sfx_tro_ruinwitch_attack", "sfx_tro_ruinwitch_die"),
    "Air Troop Launcher": ("sfx_troop_sm_airtroop_deploy", "sfx_troop_sm_airtroop_attack", "sfx_troop_sm_airtroop_die"),
    "Longshot": (None, "RangedGuardian_Atk_1", "RangedGuardian_Die"),
    "Smasher": (None, "MeleeGuardian_Atk_1", "MeleeGuardian_Die"),
    "Guardian Logger": (None, "troop_guardian_logger_attack", None),
    "Barbarian King": ("barbarian_king_deploy", "barbarian_king_attack", "barbarian_king_die"),
    "Archer Queen": ("archer_queen_deploy", "archer_queen_attack", "archer_queen_die"),
    "Grand Warden": ("grand_warden_deploy", "Grand_Warden_Default_Attack", "grand_warden_dizzy"),
    "Royal Champion": ("champ_archer_queen_dep", "warriorgirlattack", "warriorgirl_die"),
    "Minion Prince": ("MinionPrince_Default_Deploy", "MinionPrince_Default_Atk", "MinionPrince_Default_Die"),
    "Dragon Duke": ("dragonduke_default_deploy", "dragonduke_default_atk_1", "dragonduke_default_die"),
    "LASSI": ("clash_pet_dog_dep", "clash_pet_dog_atk", "clash_pet_dog_die"),
    "Mighty Yak": ("clash_pet_yak_dep", "clash_pet_yak_atk", "clash_pet_yak_die"),
    "Electro Owl": ("clash_pet_owl_dep", "clash_pet_owl_atk", "clash_pet_owl_die"),
    "Unicorn": ("clash_pet_horse_dep", "clash_pet_horse_heal", "clash_pet_horse_die"),
    "Phoenix": ("pet_phoenix_deploy", "pet_phoenix_atk", "pet_phoenix_die"),
    "Poison Lizard": ("pet_iguana_deploy", "pet_iguana_atk", "pet_iguana_die"), "Diggy": ("diggy_dep", "diggy_atk", "diggy_die"),
    "Frosty": ("pet_frosty_dep", "pet_frosty_atk", "pet_frosty_die"),
    "Spirit Fox": ("clash_pet_fennec_deploy", "clash_pet_fennec_atk", "clash_pet_fennec_die"),
    "Angry Jelly": ("Clash_Pet_Angry_Jelly_Deploy", "Clash_Pet_Angry_Jelly_Attack", "Clash_Pet_Angry_Jelly_Die"),
    "Sneezy": ("Pet_Sneezy_Deploy", "Pet_Sneezy_Attack", "Pet_Sneezy_Die"),
    "Crow": ("pet_greedyraven_deploy", "pet_greedyraven_attack_1", "pet_greedyraven_die"),
}
SHOTS = {
    "Cannon": "cannon_fire", "Archer Tower": "bow_attack", "Mortar": "mortar_fire_02_with_fall", "Air Defense": "air_def_attack",
    "Wizard Tower": "mage_attack", "X-Bow": "bow_attack", "Bomb Tower": "bomb_tower_atk", "Eagle Artillery": "ancient_fire",
    "Scattershot": "scattershot_atk", "Monolith": "monolith_atk_sfx", "Air Sweeper": "air_cannon_fire",
    "Firespitter": "Defence_FireSpitter_Shoot",
    "Multi Archer Tower": "Defence_ComboArcher_Fire", "Ricochet Cannon": "Defence_ComboCannon_Fire",
    "Firecracker Tower": "sfx_def_firecrackertower_shoot", "Revenge Tower": "defence_revengetower_attack",
}


def _takes(stems, name: str) -> list[str]:
    takes = re.compile(re.escape(name) + r"(_?\d+)?(v\d+)?$")
    found = sorted(s for s in stems if takes.fullmatch(s))
    if not found:
        raise KeyError("no sound is called %s" % name)
    return found


def wanted(library) -> dict[str, list[str]]:
    """{event: [sounds]}. Events: those above, "spell/ID", "deploy/ID", "attack/ID" and "die/ID"."""
    buildings, spells = content.ids("buildings"), content.ids("spells")
    units = {name: id for table in ("pets", "heroes", "characters") for name, id in content.ids(table).items()}
    named = dict(EVENTS) | {"spell/%d" % spells[name]: sound for name, sound in SPELLS.items()}
    for name, sounds in UNITS.items():
        named |= {"%s/%d" % (event, units[name]): sound for event, sound in zip(("deploy", "attack", "die"), sounds) if sound}
    named |= {"attack/%d" % buildings[name]: sound for name, sound in SHOTS.items()}
    stems = [n[len("sfx/"):-len(".ogg")] for n in {*library.names, *library.sums} if n.startswith("sfx/") and n.endswith(".ogg")]
    return {event: _takes(stems, sound) for event, sound in named.items()}


def files(heard: dict[str, list[str]]) -> set[str]:
    """Their asset names."""
    return {"sfx/%s.ogg" % sound for takes in heard.values() for sound in takes}


def save(library, heard: dict[str, list[str]], folder: Path) -> dict[str, list[str]]:
    """Puts them into `folder`. Returns {event: [files]}."""
    folder.mkdir(exist_ok=True)
    for file in files(heard):
        write_whole(folder / file.rsplit("/", 1)[1], library.get(file))
    return {event: ["%s/%s.ogg" % (folder.name, s) for s in takes] for event, takes in heard.items()}
