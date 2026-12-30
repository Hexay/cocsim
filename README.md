# cocsim

A battle simulator for [Clash of Clans](https://clashofclans.com/) that plays attacks exactly as the game does. Attack any
village in your browser, or run thousands of battles from Python.

![A Town Hall 12 attack in cocsim's viewer: dragons, heroes and a Rage Spell in the middle of the battle](docs/battle.jpg)

*The viewer, with the game's own art, which it can download for you. It starts with simple shapes.*

## Try it

You need [Python](https://www.python.org/downloads/) 3.10 or newer. Pick your system's line:

```sh
# Linux
pip install "cocsim[viewer] @ https://github.com/Hexay/cocsim/releases/download/v0.2.0/cocsim-0.2.0-cp310-abi3-manylinux_2_17_x86_64.manylinux2014_x86_64.whl"
# Windows
pip install "cocsim[viewer] @ https://github.com/Hexay/cocsim/releases/download/v0.2.0/cocsim-0.2.0-cp310-abi3-win_amd64.whl"
# Mac
pip install "cocsim[viewer] @ https://github.com/Hexay/cocsim/releases/download/v0.2.0/cocsim-0.2.0-cp310-abi3-macosx_10_12_x86_64.macosx_11_0_arm64.macosx_10_12_universal2.whl"
```

Then:

```sh
cocsim view
```

It downloads the game's tables the first time (4 MB) and opens your browser. Press **Download** in the Attack window to see
battles as the game draws them; that takes a minute or two. You can:

- attack a village of any Town Hall with any army, or let the computer attack
- pause, go back, move a troop and see what would have happened
- build villages, and share attacks as a video or a file

[Everything the viewer does](docs/viewer.md)

> [!IMPORTANT]
> **Matches the game step for step.** All 92 recorded war battles, Town Hall 5 to 19, play out the same from the first
> step to the last. A battle cocsim cannot play exactly raises an error instead of returning a guess.

| Speed, one core | Real time | Typical war battle | Memory |
| :---: | :---: | :---: | :---: |
| **6,300 steps/s** | **100× faster** | **1.2 s** | **177 MB** |

## Install from source

You need Python 3.10+ and [Rust](https://rustup.rs/) 1.88+.

```sh
git clone https://github.com/Hexay/cocsim.git
cd cocsim
pip install ".[viewer]"
cocsim fetch
```

cocsim ships no game data. `cocsim fetch` downloads the tables from the game's public asset server into `~/.cocsim`, or
`$COCSIM_HOME`; `cocsim view` does it by itself.

## Use from Python

The same input always gives the same battle, in the game's own 16 ms steps.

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
| Steps per second, per core | 6,300 (one step is 16 ms of battle) |
| CPU time per battle | 1.2 s median, 0.1 to 2.8 s |
| Battle length | 137 s median |
| Peak memory | 177 MB, mostly the game's tables |

Small battles are much faster. The example battle, 93 s on a small Town Hall 9 base, shows how threads scale:

| Threads | Battles/s | Steps/s | Peak memory |
| ---: | ---: | ---: | ---: |
| 1 | 5.3 | 31,000 | 175 MB |
| 4 | 20.3 | 118,000 | 203 MB |
| 8 | 34.2 | 199,000 | 241 MB |

Loading the tables takes 0.7 s, once per `Simulator`. Measure your own machine or battle with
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
