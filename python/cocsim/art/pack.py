"""Gathers the sprites that are used into a few image pages and one art.json, the format viewer/src/art.ts reads."""
import json
from pathlib import Path

import numpy as np
from PIL import Image

from cocsim.art.banks import NONE
from cocsim.art.sprites import SpriteFile, read_sprites
from cocsim.art.textures import read_texture

PAGE = 4096
GAP = 8     # keeps neighbours out of the smaller versions a zoomed-out view uses
HIDDEN = {"gearup", "bounds", "Bounds"}     # parts the game shows only outside battles


class Pages:
    """Places images on pages, tallest first, in rows."""

    def __init__(self, sizes: dict):
        self.at, self.heights = {}, []
        x = y = row = 0
        page = 0
        for key, (w, h) in sorted(sizes.items(), key=lambda s: -s[1][1]):
            if x + w > PAGE:
                x, y, row = 0, y + row, 0
            if y + h > PAGE:
                self.heights.append(y + row)
                page, x, y, row = page + 1, 0, 0, 0
            self.at[key] = page, x, y
            x, row = x + w, max(row, h)
        self.heights.append(y + row)


def _flat(values: np.ndarray) -> list[float]:
    return values.round(4).ravel().tolist()


class Pack:
    def __init__(self, library):
        self.library = library
        self.files: dict[str, SpriteFile] = {}
        self.ids: dict[tuple, int] = {}         # (file, id in the file) -> id in the pack
        self.shapes, self.clips = {}, {}
        self.matrices, self.colors = {}, {}
        self.models, self.skins = {}, {}

    def use(self, file: str, export: str) -> int | None:
        if file not in self.files:
            self.files[file] = read_sprites(self.library.get(file))
        found = self.files[file].exports.get(export)
        return None if found is None else self._add(file, found)

    def _add(self, file: str, id: int) -> int | None:
        source = self.files[file]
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
        frames = [[n for child, matrix, color in frame if children[child] is not None
                   for n in (child, -1 if matrix == NONE else self._number(self.matrices, bank.matrices[matrix]),
                             -1 if color == NONE else self._number(self.colors, bank.colors[color]))]
                  for frame in clip.frames]
        self.clips[new] = {"rate": clip.rate, "children": children, "blends": clip.blends, "frames": frames}
        return new

    def add_model(self, key: str, model, motions: dict, skin: np.ndarray):
        """`motions`: {action: {"rate", "start", "bones"}}, from read_motion."""
        self.skins[key] = np.dstack([skin[..., :3], np.full(skin.shape[:2], 255, np.uint8)])
        self.models[key] = {
            "points": _flat(model.points), "uvs": model.uvs, "joints": model.joints.ravel().tolist(),
            "weights": _flat(model.weights), "corners": model.corners.ravel().tolist(),
            "motions": {action: {"rate": m["rate"], "start": m["start"], "frames": [_flat(b) for b in m["bones"]]}
                        for action, m in motions.items()}}

    @staticmethod
    def _number(seen: dict, value: tuple) -> int:
        return seen.setdefault(tuple(round(v, 4) for v in value), len(seen))

    def _image(self, file: str, texture: int) -> np.ndarray:
        found = self.files[file].textures[texture]
        if isinstance(found, str):
            return read_texture(self.library.get("%s/%s" % (file.rsplit("/", 1)[0], found)))
        return read_texture(found)

    def _pieces(self) -> tuple[dict, dict]:
        """What the shapes use of each texture, as {(texture key, box): pixels}, and each command's box."""
        wanted, boxes, pieces = {}, {}, {}
        for id, commands in self.shapes.items():
            for i, (file, texture, points) in enumerate(commands):
                wanted.setdefault((file, texture), []).append((id, i, points))
        for key, users in wanted.items():
            image = self._image(*key)       # one at a time: whole textures are up to 64 MB each
            h, w = image.shape[:2]
            for id, i, points in users:
                us, vs = [p[2] * w for p in points], [p[3] * h for p in points]
                x0, y0 = max(int(min(us)) - 1, 0), max(int(min(vs)) - 1, 0)
                x1, y1 = min(int(max(us)) + 2, w), min(int(max(vs)) + 2, h)
                boxes[id, i] = piece = key, (x0, y0, x1, y1)
                if piece not in pieces:
                    pieces[piece] = image[y0:y1, x0:x1].copy()
                self.shapes[id][i] = [(p[0], p[1], u - x0, v - y0) for p, u, v in zip(points, us, vs)]
        return pieces, boxes

    def save(self, folder: Path, cast: dict):
        pieces, boxes = self._pieces()
        pieces["white"] = np.full((4, 4, 4), 255, np.uint8)
        pieces |= {("skin", key): skin for key, skin in self.skins.items()}
        pages = Pages({k: (p.shape[1] + GAP, p.shape[0] + GAP) for k, p in pieces.items()})
        sheets = [np.zeros((h, PAGE, 4), np.uint8) for h in pages.heights]
        for key, piece in pieces.items():
            page, x, y = pages.at[key]
            sheets[page][y:y + piece.shape[0], x:x + piece.shape[1]] = piece

        shapes = {}
        for id, commands in self.shapes.items():
            shapes[id] = []
            for i, points in enumerate(commands):
                page, x, y = pages.at[boxes[id, i]]
                shapes[id].append([page, [round(n, 5) for px, py, u, v in points
                                          for n in (px, py, (u + x) / PAGE, (v + y) / pages.heights[page])]])
        for key, model in self.models.items():
            page, x, y = pages.at["skin", key]
            h, w = self.skins[key].shape[:2]
            uvs = (model["uvs"] * [w, h] + [x, y]) / [PAGE, pages.heights[page]]
            model |= {"page": page, "uvs": uvs.round(5).ravel().tolist()}
        for i, sheet in enumerate(sheets):
            Image.fromarray(sheet).save(folder / ("page%d.png" % i), compress_level=4)
        page, x, y = pages.at["white"]
        (folder / "art.json").write_text(json.dumps({
            "pages": ["page%d.png" % i for i in range(len(sheets))],
            "white": [page, (x + 2) / PAGE, (y + 2) / pages.heights[page]],
            "shapes": shapes, "clips": self.clips, "matrices": list(self.matrices), "colors": list(self.colors),
            "models": self.models, "cast": cast,
        }, separators=(",", ":")))
        print("%d shapes and %d clips on %d pages" % (len(shapes), len(self.clips), len(sheets)))
