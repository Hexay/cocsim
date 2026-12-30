"""Reads the heroes' 3D models and animations: .glb files whose JSON is a FlatBuffer with FlexBuffers inside.

Matrices are row-major 3x4: a point is a column on their right. Models stand on y = 0 and y is up."""
import struct
from dataclasses import dataclass

import numpy as np
from flatbuffers import flexbuffers

from cocsim.art.flat import Table, root

ODIN = "SC_odin_format"
ROTATION, POSITION, SCALE, SCALE_PER_AXIS = 2, 4, 8, 16     # what a packed track stores
UNIT = 32767
# where the 2nd to 4th weights of a vertex are, their highest number, and the share that stands for: 1 / share.
# The first weight is what is left. Shares found by trial: with these every vertex has its largest weight first.
WEIGHTS = ((21, 2047, 2), (10, 2047, 4), (0, 1023, 8))
ACCESSORS, VIEWS, EXTENSIONS, MESHES, NODES, SKINS = 0, 3, 6, 12, 13, 17


@dataclass
class Model:
    points: np.ndarray      # vertex x (x, y, z)
    uvs: np.ndarray
    joints: np.ndarray      # vertex x 4 indexes into `names`
    weights: np.ndarray
    corners: np.ndarray     # triangle x 3 vertices
    names: list[str]        # the bones
    inverse: np.ndarray     # bone x 4 x 4, from the model at rest to the bone


def _open(data: bytes) -> tuple[Table, bytes, dict]:
    size = struct.unpack_from("<I", data, 12)[0]
    top = root(data[20:20 + size])
    return top, data[28 + size:], flexbuffers.Loads(top.raw(EXTENSIONS))[ODIN]


def _start(top: Table, accessor: int) -> tuple[int, int]:
    """Where an accessor's numbers start, and how many there are."""
    entry = top.tables(ACCESSORS)[accessor]
    return top.tables(VIEWS)[entry.number(0)].number(2) + entry.number(1), entry.number(3)


def read_model(data: bytes) -> Model:
    top, blob, odin = _open(data)
    layout = {a["name"]: (a["offset"] + d["offset"], d["stride"])
              for d in odin["meshDataInfos"][0]["vertexDescriptors"] for a in d["attributes"]}
    corners = []
    for mesh in top.tables(MESHES):
        for part in mesh.tables(3):
            at, count = _start(top, part.number(3))
            corners.append(np.frombuffer(blob, "<u2", count, at).reshape(-1, 3))
    corners = np.concatenate(corners)
    base, count = top.tables(VIEWS)[odin["bufferView"]].number(2), int(corners.max()) + 1

    def attribute(name, kind, width):
        offset, stride = layout[name]
        return np.ndarray((count, width), kind, blob, base + offset, (stride, np.dtype(kind).itemsize)).copy()

    packed = attribute("a_boneweights", "<u4", 1)[:, 0]
    others = [(packed >> shift & top_value) / top_value / share for shift, top_value, share in WEIGHTS]
    weights = np.stack([1 - sum(others), *others], 1)
    skin, nodes = top.tables(SKINS)[0], top.tables(NODES)
    bones = [j for j, in skin.structs(3, "I")]
    at, _ = _start(top, skin.number(2))
    inverse = np.frombuffer(blob, "<f4", 16 * len(bones), at).reshape(-1, 4, 4).transpose(0, 2, 1)
    return Model(attribute("a_pos", "<f4", 3), attribute("a_uv0", "<i2", 2) / UNIT, attribute("a_boneindex", "u1", 4),
                 weights, corners, [nodes[b].text(6) for b in bones], inverse)


def _track(words: np.ndarray, width: int, frames: int) -> np.ndarray:
    """Frames x width. A track is a count, that many frames, then minus how long the last one holds, and so on."""
    out, at = [], 0
    while at < len(words):
        count = int(words[at])
        out.extend(words[at + 1:at + 1 + count * width].reshape(-1, width))
        at += 1 + count * width
        if at < len(words):
            out.extend([out[-1]] * -int(words[at]))
            at += 1
    if len(out) != frames:
        raise ValueError("a track has %d frames instead of %d" % (len(out), frames))
    return np.array(out, float)


def _matrices(rotation: np.ndarray, position: np.ndarray, scale: np.ndarray) -> np.ndarray:
    x, y, z, w = (rotation / np.linalg.norm(rotation, axis=1, keepdims=True)).T
    out = np.zeros((len(x), 4, 4))
    out[:, :3, :3] = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                               [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                               [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]).transpose(2, 0, 1)
    out[:, :3, :3] *= scale[:, None, :]
    out[:, :3, 3] = position
    out[:, 3, 3] = 1
    return out


def read_motion(data: bytes, model: Model) -> tuple[float, np.ndarray]:
    """Frames a second, and frame x bone x 3 x 4: where each frame moves the parts of the model at rest."""
    top, blob, odin = _open(data)
    animation = odin["animation"]
    packed, frames = animation["packed"], animation["keyframeCount"]

    def numbers(key, kind):
        at, count = _start(top, packed[key])
        return np.frombuffer(blob, kind, count, at)

    words, rest, turned = numbers("dataAccessor", "<i2"), numbers("nodeAccessor", "<f4"), numbers("uintAccessor", "<i2")
    local, at = {}, 0
    for i, track in enumerate(packed["nodes"]):
        flags, size = track["flags"], track["dataSize"]
        axes = 3 if flags & SCALE_PER_AXIS else 1
        parts = [4 * bool(flags & ROTATION), 3 * bool(flags & POSITION), axes * bool(flags & SCALE)]
        position, scale, steps = rest[8 * i:8 * i + 3], rest[8 * i + 3:8 * i + 6], rest[8 * i + 6:8 * i + 8]
        values = _track(words[at:at + size], sum(parts), frames) if size else np.zeros((frames, 0))
        at += size
        turns, moves, sizes = np.split(values, np.cumsum(parts)[:2], axis=1)
        local[track["nodeIndex"]] = _matrices(
            turns if parts[0] else np.tile(turned[4 * i:4 * i + 4], (frames, 1)).astype(float),
            position + (moves * steps[0] if parts[1] else np.zeros((frames, 3))),
            scale + (sizes * steps[1] if parts[2] else np.zeros((frames, 3))))

    nodes, world = top.tables(NODES), {}

    def place(i: int) -> np.ndarray:
        if i not in world:
            node = nodes[i]
            own = local.get(i)
            if own is None:
                own = _matrices(*(np.array([[v for v, in node.structs(field, "f")] or default], float)
                                  for field, default in ((7, (0, 0, 0, 1)), (10, (0, 0, 0)), (8, (1, 1, 1)))))
            parent = ((flexbuffers.Loads(node.raw(2)) if node.raw(2) else {}).get(ODIN) or {}).get("parent")
            world[i] = own if parent is None else place(parent) @ own
        return world[i]

    by_name = {node.text(6): i for i, node in enumerate(nodes)}
    still = np.broadcast_to(np.eye(4), (frames, 4, 4))
    bones = [np.broadcast_to(place(by_name[n]), (frames, 4, 4)) @ m if n in by_name else still
             for n, m in zip(model.names, model.inverse)]
    return animation["frameRate"], np.stack(bones, 1)[:, :, :3]
