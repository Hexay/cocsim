# cocsim

A deterministic battle simulator for [Clash of Clans](https://clashofclans.com/), written in Rust with a Python API.

Give it a village, an army and a plan, or a replay document, and it plays the attack in the game's own 16 ms steps on
the game's own data tables. The same input always gives the same battle.

> [!IMPORTANT]
> **Matches the game step for step.** All 92 recorded war battles, Town Hall 5 to 19, play out the same from the first
> step to the last. A battle cocsim cannot play exactly raises an error instead of returning a guess.

| Speed, one core | Real time | Typical war battle | Memory |
| :---: | :---: | :---: | :---: |
| **4,200 steps/s** | **67× faster** | **1.8 s** | **173 MB** |

## Install

You need Python 3.10+ and [Rust](https://rustup.rs/) 1.88+. Only Linux is tested.

```sh
git clone https://github.com/Hexay/cocsim.git
cd cocsim
pip install .
cocsim fetch
```

cocsim ships no game data. `cocsim fetch` downloads the tables (4 MB) from the game's public asset server into
`~/.cocsim`, or `$COCSIM_HOME`.

## Use

```sh
cocsim run examples/dragons.json
# examples/dragons.json: 2 stars, 83%, 93.3 s (spent)
```

```python
import json
import cocsim

sim = cocsim.Simulator()
battle = json.load(open("examples/dragons.json"))

result = sim.run(battle)
print(result.stars, result.percent, result.seconds)
```

A battle is a [scenario](docs/scenarios.md) or one of the game's own replay documents; `cocsim split` turns a replay
into a scenario you can edit. `run` releases the GIL, so one `Simulator` can play battles on many threads.
`run(battle, trace=True)` also returns every unit and building over time in `result.raw["trace"]`.

- [Play a battle step by step](docs/stepping.md): `sim.reset(battle)`, then deploy, step, observe and fork.
- [Watch, change and compare battles, and build villages](docs/viewer.md) in the browser.
- [Train a policy to attack](docs/rl.md) with reinforcement learning.

## Accuracy

The goal is the same battle as the game, step for step. All 92 war battles recorded in the game so far, on Town Halls 5
to 19, play the same from the first step to the last: every unit's and building's position and health, the end time, the
stars and the percentage. They were recorded on content 19.32.12 to 19.32.26.

A battle that needs something cocsim cannot play raises `cocsim.Unsupported` instead of returning a guess.
[`tests/test_coverage.py`](tests/test_coverage.py) plays one battle with each troop, spell, equipment, pet, defense and
trap of the game's tables. Known limits:

- Event items, crafted defenses of past seasons and some rarely seen troops, squads, equipment and guardian levels are
  implemented but were never compared with a recorded battle.
- Only the home village is simulated.

## Performance

The 92 recorded war battles on a Ryzen 7 9700X that was also running other work, four battles at a time:

| | |
| --- | --- |
| Steps per second, per core | 4,200 (one step is 16 ms of battle) |
| CPU time per battle | 1.8 s median, 0.2 to 4.1 s |
| Battle length | 137 s median |
| Peak memory | 173 MB, mostly the game's tables |

Small battles are much faster. The example battle, 93 s on a small Town Hall 9 base, shows how threads scale:

| Threads | Battles/s | Steps/s | Peak memory |
| ---: | ---: | ---: | ---: |
| 1 | 3.5 | 20,000 | 186 MB |
| 4 | 12.9 | 75,000 | 258 MB |
| 8 | 17.4 | 101,000 | 353 MB |

Loading the tables takes 0.8 s, once per `Simulator`. Measure your own machine or battle with
`python examples/benchmark.py [BATTLE.json]`.

## Development

```sh
pip install maturin pytest gymnasium numpy
maturin develop --profile fast
pytest
cargo test --profile fast
```

| Path | Contents |
| --- | --- |
| `src/` | the simulator; `api.rs` is its entry point |
| `python/cocsim/tables/` | builds the simulator's tables from the game's |
| `python/cocsim/replay/` | reads replay documents and scenarios |
| `python/cocsim/rl/` | the attack environment, training and evaluation |
| `python/cocsim/art/` | the viewer's optional download of the game's art |
| `python/cocsim/viewer/`, `viewer/` | the viewer's server and its browser client |

The most useful bug report is a replay document that cocsim plays differently from the game. Please never commit game
files.

## Legal

cocsim is an independent project, not affiliated with or endorsed by Supercell. Clash of Clans and its assets belong to
Supercell; the downloaded files are for your own use, and none are part of this repository. This material is unofficial and is
not endorsed by Supercell. For more information see Supercell's Fan Content Policy: www.supercell.com/fan-content-policy. cocsim is licensed under the [Apache License 2.0](LICENSE).
