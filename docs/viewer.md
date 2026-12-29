# Viewer

```sh
pip install ".[viewer]"         # ".[rl]" to watch a trained policy
python -m cocsim.viewer.server --checkpoint runs/first/latest.pt
```

Then open http://localhost:8790. It needs imported bases ([rl.md](rl.md)). Only this machine can connect.

- **Watch** the policy, the scripted or the random attacker, at up to 8× speed. Drag the timeline to any moment; blue marks
  are taps, stars are stars.
- **See what the policy weighs**: the odds of each kind of action, where it would put it, and the result it expects.
- **Take over** at any moment, or hand the battle to another attacker. It goes on from exactly there; the first battle
  is kept.
- **Play** yourself: choose You as the attacker, pick a troop, click the map.
- **Save** the battle as a replay document, which `cocsim run` plays the same.

## The game's own look and sound

By default the viewer draws its own simple shapes. To see battles as the game draws them (Town Hall 9 and the agent's army):

```sh
pip install ".[art]"
python -m cocsim.art.fetch      # about a minute the first time
```

This downloads the sprites, hero models and sounds from the game's public asset server to `~/.cocsim/art/` on your computer;
the viewer uses them from then on. Delete that folder to go back to the shapes.

They are Supercell's, for your own non-commercial use: don't commit, publish or share them, or screenshots passed off as the
game. This material is unofficial and is not endorsed by Supercell. For more information see Supercell's Fan Content Policy:
www.supercell.com/fan-content-policy.

Positions, health, targets and turret angles come from the simulator. The size of the heroes, the dragons' breath and which
sound goes with what are matched by eye and ear, since the game's files don't say.

## Moving around

Drag to move the map and scroll to zoom. Hidden traps and Teslas can be shown; the policy never sees them.

## Changing it

The client is in `viewer/` (TypeScript, React, a canvas) and its build in `python/cocsim/viewer/static/`: after a change, run
`npm run build` there. `npm run dev` serves it with live reload against a running server. `python/cocsim/art/` turns the
game's files into the pages and `art.json` that `viewer/src/art.ts` reads.
