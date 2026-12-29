# Learning to attack

`cocsim.rl` trains a policy that attacks Town Hall 9 bases it has never seen with a fixed army: 10 Dragons, 4 Balloons,
5 Lightning, 2 Rage, Barbarian King and Archer Queen (`rl/army.py`).

```sh
pip install ".[rl]"
python -m cocsim.rl.bases FOLDER                        # import bases into ~/.cocsim/bases
python -m cocsim.rl.train runs/first --minutes 60
python -m cocsim.rl.evaluate random scripted runs/first/latest.pt
```

**Bases** are other people's layouts, so they are not in the repository. The importer reads a folder of `bases/` and
`panels/` lists, which keep near-duplicates on one side of the train / test split. Training also mirrors and turns them.

**Environment** (`rl/env.py`, Gymnasium). An action is a kind (wait, a troop, a hero, a spell, an ability) and a target: one
of 48 deploy points around the base for troops and heroes, a building for spells. The next choice comes a tenth of a
second after a tap and half a second after waiting. The reward is the gain in stars plus destruction, so an attack is
worth 0 to 4. Illegal actions are masked, and the policy sees only what an attacker could (docs/stepping.md).

The first action cannot be to wait: nothing changes until something is deployed, and the clock has not started.

**Policy** (`rl/policy.py`): a small transformer over one token per building, unit, spell and deploy point (walls are left
out). It picks a kind, then points at a target.

**Training** (`rl/train.py`) is PPO. Battles run on threads and none waits for another (`rl/fleet.py`). `log.jsonl` has a line
per iteration; its stars are from training bases with exploration, so judge a policy by `evaluate` alone.

**Evaluation** (`rl/evaluate.py`) uses the held-out bases, with 95% intervals over bases. `random` and `scripted` are the
attackers to beat.
