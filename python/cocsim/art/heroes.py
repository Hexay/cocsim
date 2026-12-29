"""The heroes, which the game draws from 3D models."""
import csv

from cocsim import content
from cocsim.art.models import read_model, read_motion
from cocsim.art.textures import read_texture

DETAIL = ".loda1.glb"       # the middle of the game's three versions
ACTIONS = ("walk", "idle", "attack")


def gather(names, library, animations, pack) -> dict:
    """{hero's id: its key in the pack}, once the pack holds each hero's default look."""
    rows = list(csv.reader(library.get("logic/skins.csv").decode().splitlines()))
    skins = {row[0]: dict(zip(rows[0], row)) for row in rows[2:] if row and row[0]}
    ids, out = content.ids("heroes"), {}
    for name in names:
        skin = skins[content.table("heroes")[name][0]["DefaultSkin"]]
        model = read_model(library.get(skin["Geometry"].replace(".glb", DETAIL)))
        motions = {}
        for action in ACTIONS:
            row = animations[skin["Animation"]][action]
            rate, bones = read_motion(library.get(row["SCW"]), model)
            motions[action] = {"rate": rate, "start": int(row.get("LoopStartFrame", 0)), "bones": bones}
        out[ids[name]] = name
        pack.add_model(name, model, motions, read_texture(library.get(skin["Texture"])))
    return out
