"""Which of the game's sounds a battle needs. The game's list of what plays when is not published: these are by file name."""
from pathlib import Path

from cocsim import content
from cocsim.tables.common import gids

EVENTS = {
    "destroyed": "building_destroyed_01", "Lightning": "bottle_break_04_lightning_01", "Rage": "bottle_rage_magic_07v2",
    "star1": "clash_get_first_star_01", "star2": "clash_get_second_star_01", "star3": "clash_get_third_star_01",
}
# table, name -> its sounds on arriving, dying and shooting
VOICES = {
    ("characters", "Dragon"): ("dragon_deploy_01", "dragon_die_01", None),
    ("characters", "Balloon"): ("balloon_deploy_02", "balloon_die_01", None),
    ("heroes", "Barbarian King"): ("barbarian_king_deploy", "barbarian_king_die_01", None),
    ("heroes", "Archer Queen"): ("archer_queen_deploy_01", "archer_queen_die_01", "archer_queen_attack_01"),
    ("buildings", "Cannon"): (None, None, "cannon_fire_01"),
    ("buildings", "Air Defense"): (None, None, "air_def_attack_02"),
}


def gather(library, folder: Path) -> dict:
    """{event: file}, once the files are in `folder`. Events: those above, "deploy/ID", "die/ID" and "shot/PROJECTILE"."""
    out, projectiles = dict(EVENTS), gids("projectiles")
    for spell in ("Lightning", "Rage"):
        out["spell/%d" % content.ids("spells")[spell]] = out.pop(spell)
    for (table, name), (deploy, die, shoot) in VOICES.items():
        id = content.ids(table)[name]
        out |= {"%s/%d" % (event, id): sound for event, sound in (("deploy", deploy), ("die", die)) if sound}
        for row in content.table(table)[name] if shoot else ():
            if row.get("Projectile"):
                out["shot/%d" % projectiles[row["Projectile"]]] = shoot
    folder.mkdir(exist_ok=True)
    for sound in set(out.values()):
        (folder / (sound + ".ogg")).write_bytes(library.get("sfx/%s.ogg" % sound))
    return {event: "%s/%s.ogg" % (folder.name, sound) for event, sound in out.items()}
