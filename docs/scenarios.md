# Scenarios

A scenario is a JSON object with a `base`, an `army` and a `plan`. [`examples/dragons.json`](../examples/dragons.json) is
a complete one, and `cocsim split replay.json` turns a recorded battle into one.

Names are the `Name` column of the game's tables (`~/.cocsim/<version>/logic/*.csv`), so the Lightning Spell is
`Lightning`. A GlobalID works in place of a name. Levels count from 1, as in the game.

## Base

| Key | Value |
| --- | --- |
| `town_hall` | Town Hall level |
| `match_type` | `5` war (default): traps and hidden buildings are revealed by the game. `1` multiplayer battle |
| `buildings` | `{"name", "level", "x", "y"}`, walls included. `x`, `y`: the tile of the building's corner |
| `traps` | the same |
| `heroes` | `{"hero", "level", "x", "y"}`: the hero's flag. `"mode": 1` for a Grand Warden in the air |
| `clan_castle` | `{"unit" or "spell", "level", "count"}` |
| `troop_levels` | `{troop: level}` of the owner, needed only by Town Hall variants |

A building can have `"alt_mode": true` (X-Bow aiming at air too, Inferno Tower at many targets), and so can a `Skeleton Trap`
for air. Both can have a `client` object with the game's own fields for what has no key here. An `Air Sweeper` or `Firespitter` can have `"aim"`, the degrees it points from +x
towards +y, and a `Spell Tower` `"weapon"`, a name of `weapons.csv` such as `SpellTowerRage`. A `Crafting Station` can have
`"crafted": {"name", "modules": [1, 1, 1]}`: the crafted defense in use (`seasonal_defense_archetypes.csv`)
and the levels of its three modules.

## Army

| Key | Value |
| --- | --- |
| `town_hall` | Town Hall level |
| `units`, `sieges` | `{"unit", "count"}` |
| `spells` | `{"spell", "count"}` |
| `troop_levels`, `spell_levels` | `{name: level}`, siege machines among the troops |
| `heroes` | `{"hero", "level", "mode", "equipment": [{"name", "level"}], "pet": {"name", "level"}}` |
| `clan_castle` | `{"units": [{"unit" or "spell", "level", "count"}], "capacity"}` |
| `auto_abilities` | Whether a dying hero uses its ability on its own (the game's Auto Use Hero Abilities), default `true` |

## Plan

`seed` is the battle's random seed: the start time of the battle in the game. Every list below holds one row per tap,
with `t_ms`, the time since the first tap, and `x`, `y` in thousandths of a tile.

| Key | Row |
| --- | --- |
| `deploys` | `{"unit"}`, one unit per row. `"cc": true` deploys the siege machine or the Clan Castle |
| `spells` | `{"spell"}`. `"cc": true` casts a donated one |
| `heroes` | `{"hero"}` |
| `abilities` | `{"hero"}`, without `x`, `y` |
| `unit_abilities` | `{"unit"}`, without `x`, `y`: a siege machine's self-destruct |
| `recalls` | `{"index", "side"}`: places a recalled unit again |

`surrender_ms` ends the battle early. Rows at the same time run in the order of the table's keys, unless they carry an
`order` number.
