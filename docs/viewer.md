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

Drag to move the map and scroll to zoom. Hidden traps and Teslas can be shown; the policy never sees them.

The client is in `viewer/` (TypeScript, React, a canvas) and its build in `python/cocsim/viewer/static/`: after a change, run
`npm run build` there. `npm run dev` serves it with live reload against a running server. The shapes are drawn by the
client; no game art is used.
