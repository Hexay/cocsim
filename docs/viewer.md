# Viewer

```sh
cocsim view     # --port 8791 if 8790 is taken, --checkpoint runs/first/latest.pt adds a trained policy (install ".[rl]")
```

This opens http://127.0.0.1:8790. Only this machine can connect, and Ctrl+C stops it.

It opens with what an attack needs: a village, an army and who attacks. The map fills the window, with only the controls for what
you are doing; the eye at the top right sets what is shown and heard, and has a gold dot when that differs from the start.

- **Attack a village** of any Town Hall: a starter village, one of yours or an imported one.
- **Set up the whole army**: troops, super troops, spells, siege machines, squads, heroes with their equipment and pets, and what
  the Clan Castle gives, at the levels a Town Hall allows. Click a picture to add one, right-click to take one out. Start from a suggested army, a recorded battle's, one you saved, or an
  army link from the game; **Copy link** makes one.
- **Watch a real battle** played back from its recorded taps, or open a replay you saved.
- **Try something different** at any moment of a battle: take over, hand it to the automatic attacker, or move its troops.
  It goes on from exactly there; the first battle is kept.
- **Move troops**: drag a troop, spell or hero to another place, give it another time, take it out or add one. The battle is
  played again from just before the change, with undo and redo. A tap the game refuses is struck out and says why.
- **Compare** two battles side by side on one clock: the attack before and after a change, or any two.
- **Share**: record a clip of what is on screen as a video file, with the battle's sounds, or save the battle as a replay
  document, which `cocsim run` plays the same.
- **Attack it yourself**. Click to place one, hold the button to go on placing, or drag a card onto the map. Tapping where no troop can be put shows that ground in red for a few seconds. An attack places one siege
  machine, however many it brings.
- **Move through time**: Space plays and pauses, up to 8× speed, or drag the timeline. Blue marks are taps, stars are stars.
- **See what a policy weighs**: the odds of each kind of action, where it would put it, and the result it expects. Policies are
  trained for Town Hall 9 ([rl.md](rl.md)).

## Village editor

Open a starter village, an empty map, one of yours or an imported one. Pick a building, trap or hero below the map and click to
place it, or drag its card onto the map; hold and drag to draw walls. Drag things to move them, click one for its level and mode beside it. The numbers show how many
your Town Hall still allows. Save it, export it as a file, or attack it right away.

Your villages and armies are kept in `~/.cocsim/own/`. An exported village is the `base` of a [scenario](scenarios.md).

Some buildings have more to set: which way an Air Sweeper or Firespitter points, a Spell Tower's spell, the crafted defense on a
Crafting Station with the levels of its modules, and the troops that defend from the Clan Castle. Those come at the level a Town
Hall two higher would train, as in recorded battles. A Town Hall's weapon has one level in this version of the game, so there is
nothing to set. Defending heroes below Town Hall 6 can't be simulated. The station looks like the defense crafted on it.

## Importing villages

`python -m cocsim.viewer.villages VILLAGES REPLAYS` reads a folder with `thN/NAME/base.json` files and a folder of replay documents, and keeps what the
viewer needs in `~/.cocsim/villages/`, without players' names. Other people's villages stay on your computer: don't commit them.

## The game's own look and sound

The first time it starts, the viewer downloads the game's own art. You can attack meanwhile, with simple shapes; the art appears by
itself once it is all there. Stop the download in the Attack window or behind the eye, and the viewer keeps to the shapes until you press
**Continue download**, which goes on where it was. `cocsim view --no-art` doesn't start it, and neither does a disk with less than 3 GB free. `pip install ".[art]"` and `python -m cocsim.art.fetch` do the same without the viewer.

This gets the sprites, models and sounds, about 380 MB, from the game's public asset server and turns them into about 2.1 GB in
`~/.cocsim/art/` on your computer. It takes a minute or two on a fast connection, longer with little free memory. To go back to the shapes, delete that folder and start with `--no-art`.

They are Supercell's, for your own non-commercial use: don't commit, publish or share them, or screenshots passed off as the
game. This material is unofficial and is not endorsed by Supercell. For more information see Supercell's Fan Content Policy:
www.supercell.com/fan-content-policy.

Positions, health, targets, turret angles, the moment of every attack and where every shot starts and lands come from the
simulator. The game's files don't say what makes up an effect: spells, collapses and dragon fire, how high a shot flies when
its table has no height, the size of 3D characters, and which sound goes with what are matched by eye and ear.

When a new cocsim draws some of the art differently, the viewer updates those files by itself when it starts.

## Moving around

Drag to move the map and scroll, or pinch on a phone, to zoom; with the game's art, zooming out ends where its scenery does. Hidden
traps and Teslas can be shown; the policy never sees them.

## Changing it

The client is in `viewer/` (TypeScript, React, WebGL) and its build in `python/cocsim/viewer/static/`: after a change, run
`npm run build` there. The font is Inter (SIL Open Font License, `viewer/public/inter-license.txt`). `npm run dev` serves it with live reload against a running server.

`python/cocsim/art/` turns the game's files into one small image and JSON file per thing (`catalogue.py` lists them,
`parts.py` writes them), which `viewer/src/art.ts` loads when a battle first shows that thing.
