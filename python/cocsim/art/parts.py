"""One thing's art as an image and a JSON file, the format viewer/src/art.ts reads. catalogue.py says which things there are.

Decoded textures are up to 64 MB each, so `Sources` keeps only the last few and a part goes through its own one by one."""
import functools
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

from cocsim.art.banks import NONE
from cocsim.art.files import write_whole
from cocsim.art.sprites import beside, read_sprites
from cocsim.art.states import role, states
from cocsim.art.textures import read_texture

LARGEST = 4096      # pixels an image is wide or high, what every graphics card takes
TEXTURES = 4        # decoded ones kept, for the next part that uses them
MASK = 38           # the kind that starts a mask
GAP = 8             # keeps neighbours out of the smaller versions a zoomed-out view uses
# parts the game shows only outside battles, and a treasury that is half full
HIDDEN = {"gearup", "builder_out", "bounds", "Bounds", "CoinsBackHalf", "CoinsFrontHalf", "CoinsRoofHalf"}


class Rows:
    """Places images in one, tallest first, in rows."""

    def __init__(self, sizes: dict):
        area = sum((w + GAP) * (h + GAP) for w, h in sizes.values())
        widest = max((w + GAP for w, _ in sizes.values()), default=1)
        for width in (min(max(widest, math.ceil(math.sqrt(area) * 1.1)), LARGEST), LARGEST):
            self._fill(sizes, width)
            if self.height <= LARGEST:
                break
        if max(self.height, self.width) > LARGEST:
            raise ValueError("%d x %d pixels are too many for one part" % (self.width, self.height))

    def _fill(self, sizes: dict, width: int):
        self.width, self.at, x, y, row = width, {}, 0, 0, 0
        for key, (w, h) in sorted(sizes.items(), key=lambda s: -s[1][1]):
            if x + w + GAP > width:
                x, y, row = 0, y + row, 0
            self.at[key] = x, y
            x, row = x + w + GAP, max(row, h + GAP)
        self.height = y + row


class Sources:
    """The game's sprite files and their decoded textures."""

    def __init__(self, library):
        self.library = library
        self.sprites = functools.lru_cache(4)(lambda file: read_sprites(library.get(file)))
        self.image = functools.lru_cache(TEXTURES)(self._image)

    def _image(self, file: str, texture: int) -> np.ndarray:
        found = self.sprites(file).textures[texture]
        return read_texture(self.library.get(beside(file, found)) if isinstance(found, str) else found)


def _drawn(frame: list, kinds: list):
    """The pieces of a frame that show. Those after a mask's start only cut others to shape; what they would cut stays whole."""
    cutting = False
    for piece in frame:
        kind = kinds[piece[0]]
        if kind is not None:
            cutting = kind == MASK
        elif not cutting:
            yield piece


def _flat(values: np.ndarray) -> list[float]:
    return values.round(4).ravel().tolist()


class Part:
    def __init__(self, sources: Sources):
        self.sources = sources
        self.ids: dict[tuple, int] = {}         # (file, id in the file) -> id in the part
        self.shapes, self.clips = {}, {}
        self.matrices, self.colors = {}, {}
        self.model = self.skin = None

    def file(self, name: str) -> bytes:
        return self.sources.library.get(name)

    def use(self, file: str | None, export: str | None) -> int | None:
        """The sprite's id, or None if the file has no such sprite."""
        found = self.sources.sprites(file).exports.get(export) if file and export else None
        return None if found is None else self._add(file, found)

    def _add(self, file: str, id: int) -> int | None:
        source = self.sources.sprites(file)
        if (file, id) in self.ids:
            return self.ids[file, id]
        if id not in source.shapes and id not in source.clips:
            return None                         # text or a mask
        new = self.ids[file, id] = len(self.ids)
        if id in source.shapes:
            self.shapes[new] = [(file, texture, points) for texture, points in source.shapes[id]]
            return new
        clip, bank = source.clips[id], source.banks.get(source.clips[id].bank)
        children = [None if name in HIDDEN else self._add(file, child) for child, name in zip(clip.children, clip.names)]
        kinds = [source.masks.get(child) for child in clip.children]
        frames = [[n for child, matrix, color in _drawn(frame, kinds) if children[child] is not None
                   for n in (child, -1 if matrix == NONE else self._number(self.matrices, bank.matrices[matrix]),
                             -1 if color == NONE else self._number(self.colors, bank.colors[color]))]
                  for frame in clip.frames]
        self.clips[new] = {"rate": clip.rate, "children": children, "blends": clip.blends, "frames": frames}
        lengths = [len(source.clips[c].frames) if c in source.clips else 0 for c in clip.children]
        if any(roles := [role(name, n) for name, n in zip(clip.names, lengths)]):
            self.clips[new]["roles"] = roles
        if spans := states(clip.labels):
            self.clips[new]["states"] = spans
        return new

    def set_model(self, model, motions: dict, skin: np.ndarray):
        """`motions`: {action: {"rate", "start", "bones"}}, from read_motion."""
        self.skin = np.dstack([skin[..., :3], np.full(skin.shape[:2], 255, np.uint8)])
        self.model = {
            "points": _flat(model.points), "uvs": model.uvs, "joints": model.joints.ravel().tolist(),
            "weights": _flat(model.weights), "corners": model.corners.ravel().tolist(),
            "motions": {action: {**m, "bones": None, "frames": [_flat(b) for b in m["bones"]]} for action, m in motions.items()}}
        for motion in self.model["motions"].values():
            del motion["bones"]

    @staticmethod
    def _number(seen: dict, value: tuple) -> int:
        return seen.setdefault(tuple(round(v, 4) for v in value), len(seen))

    def _cut(self) -> tuple[dict, dict]:
        """The pixels the shapes use, by (file, texture, box), and each strip as (its piece, points in pixels of it)."""
        used = {(file, texture): [] for commands in self.shapes.values() for file, texture, _ in commands}
        for id, commands in self.shapes.items():
            for at, (file, texture, points) in enumerate(commands):
                used[file, texture].append((id, at, points))
        pieces, strips = {}, {id: [None] * len(commands) for id, commands in self.shapes.items()}
        for (file, texture), uses in used.items():
            image = self.sources.image(file, texture)
            h, w = image.shape[:2]
            for id, at, points in uses:
                us, vs = [p[2] * w for p in points], [p[3] * h for p in points]
                x0, y0 = max(int(min(us)) - 1, 0), max(int(min(vs)) - 1, 0)
                x1, y1 = min(int(max(us)) + 2, w), min(int(max(vs)) + 2, h)
                key = file, texture, x0, y0, x1, y1
                if key not in pieces:
                    pieces[key] = np.array(image[y0:y1, x0:x1])
                strips[id][at] = key, [(p[0], p[1], u - x0, v - y0) for p, u, v in zip(points, us, vs)]
        # in the shapes' order, whatever order the textures came in
        return {key: pieces[key] for commands in strips.values() for key, _ in commands}, strips

    def save(self, path: Path, entry: dict):
        """Writes `path`.png and `path`.json. Places in the image are in pixels: the viewer puts it on a larger one."""
        pieces, strips = self._cut()
        if self.skin is not None:
            pieces["skin"] = self.skin
        rows = Rows({k: (p.shape[1], p.shape[0]) for k, p in pieces.items()})
        sheet = np.zeros((max(rows.height, 1), rows.width, 4), np.uint8)
        for key, piece in pieces.items():
            x, y = rows.at[key]
            sheet[y:y + piece.shape[0], x:x + piece.shape[1]] = piece
        shapes = {id: [[round(n, 3) for px, py, u, v in points for n in (px, py, u + rows.at[key][0], v + rows.at[key][1])]
                       for key, points in commands] for id, commands in strips.items()}
        if self.model:
            h, w = self.skin.shape[:2]
            self.model["uvs"] = (self.model["uvs"] * [w, h] + list(rows.at["skin"])).round(2).ravel().tolist()
        path.parent.mkdir(parents=True, exist_ok=True)
        Image.fromarray(sheet).save(path.with_name(path.name + ".png"), compress_level=1)
        # last, because a part counts as done once this one is there
        write_whole(path.with_name(path.name + ".json"), json.dumps({
            "size": [rows.width, max(rows.height, 1)], "shapes": shapes, "clips": self.clips, "matrices": list(self.matrices),
            "colors": list(self.colors), "model": self.model, "entry": entry}, separators=(",", ":")))
