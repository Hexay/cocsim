# Stepping

`Simulator.reset(battle)` returns a `Session`: the same battle `run` plays, one sub-step (16 ms) at a time.

```python
sim = cocsim.Simulator()
session = sim.reset({"base": base, "army": army})      # a plan is optional
session.deploy(4_000_008, 3 * 512, 21 * 512)            # None, or why the game refuses it
session.step(31)                                        # about half a second
session.observe()["pct"]
other = session.fork()                                  # goes its own way from here
sim.run(session.replay())                               # the same battle again
```

| Call | |
| --- | --- |
| `deploy`, `spell`, `hero`, `ability`, `surrender` | queue an action for the next sub-step |
| `redeploy(list, x, y)` | places the units of a recall again, all at one spot |
| `step(n)` | plays up to `n` sub-steps, fewer when the battle ends, and returns how many |
| `observe(reveal_all=False)` | what the attacker sees |
| `shots()` | only its projectiles, for looking at them more often |
| `fork()` | an independent copy, usable from any thread |
| `replay()` | the battle so far as a replay document |
| `summary()` | the simulator's whole answer, as in `Result.raw` |

A scenario starts at the sub-step of its plan's `t_ms` 0, when the base is revealed and troops can be placed. A replay
document starts at sub-step 0. Commands the battle already has still run at their times, so a recorded battle can be
stepped through and forked at any moment.

Things are named by GlobalID and positions are in 1/512 tile (`session.TILE`).

**Refusals.** `"tile"`: the ground is not deployable. `"army"`: none left, or a second siege machine.
`"ability"`: no live hero that can use one now. `"start"`: the base is not revealed yet. `"over"`: the battle has ended.
A refused action changes nothing.

**Observations.** A dict of rows; `session.FIELDS` names the columns. Hitpoints are x100, levels are indexes from 0, and
team 0 attacks. A unit is `waiting` while it is a squad member that has yet to come out. `invisible` is what a spell or an
ability cloaks, and a unit is `recalled` while it is off the map. `recalled` lists the units that wait to be placed again:
the `list` for `redeploy`, whether it takes `castle=True`, and the unit. `time_left` is in sub-steps, None
until the first deploy starts the clock. Traps appear once triggered and Hidden Teslas once they come up; `reveal_all=True`
adds both and the defending Clan Castle's troops.

**Exactness.** `run` is a loop over the same step, and [`tests/test_session.py`](../tests/test_session.py) checks that
stepped, forked and re-run battles have the digests of `run`. A step that needs something cocsim cannot play raises
`Unsupported`, and so does every later call on that session.

Placing a portal is not an action yet; it still works in a battle's own commands.
