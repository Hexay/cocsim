"""Reads the game's sprite files (.sc, version 6): shapes cut from textures, and clips that animate them."""
import struct
from collections.abc import Iterator
from dataclasses import dataclass, field

import zstandard

from cocsim.art.banks import MOVE, SCALE, Bank, read_banks, read_frames, stored_banks
from cocsim.art.flat import Table, root, sized

VERSION = 6
PRECISION = (1.0, 1.0, MOVE, SCALE)
CHUNKS = 6


@dataclass
class Clip:
    rate: int
    children: list[int]
    names: list[str]
    blends: list[int]
    bank: int
    frames: list[list[tuple]]       # child index, matrix index, color index; 0xFFFF for none
    labels: list[str]


@dataclass
class SpriteFile:
    exports: dict[str, int]
    shapes: dict[int, list[tuple]]  # texture, [(x, y, u, v)], a triangle strip
    clips: dict[int, Clip]
    masks: dict[int, int]           # id -> kind
    banks: dict[int, Bank]
    textures: list[str | bytes] = field(default_factory=list)     # an .sctx file's name or contents


def _shapes(chunk: Table, points: bytes) -> dict[int, list[tuple]]:
    vertices = [(x, y, u / 65535, v / 65535) for x, y, u, v in struct.iter_unpack("<ffHH", points)]
    return {s.number(0, "H"): [(texture, vertices[at:at + count]) for _, texture, count, at in s.structs(1, "4I")]
            for s in chunk.tables(0)}


def _clip(row: Table, strings: list[str], elements: list[int], banks: dict[int, Bank]) -> Clip:
    frames, at, bank = row.structs(8, "II"), row.number(9, default=None), row.number(10)
    if at is None:
        placed = read_frames(banks[bank].clips, row.number(12), len(frames)) if frames else []
    else:
        placed = []
        for count, _ in frames:
            numbers = elements[at:at + 3 * count]
            placed.append(list(zip(*[iter(numbers)] * 3)))
            at += 3 * count
    children = [c for c, in row.structs(5, "H")]
    blends = [b for b, in row.structs(7, "B")] or [0] * len(children)
    names = [strings[ref] for ref, in row.structs(6, "I")] or [""] * len(children)
    return Clip(row.number(2, "B", 24), children, names, blends, bank, placed, [strings[label] for _, label in frames])


def beside(file: str, texture: str) -> str:
    """The asset name of a texture that a sprite file names."""
    return "%s/%s" % (file.rsplit("/", 1)[0], texture)


def _body(data: bytes) -> tuple[Table, bytes, int]:
    """The header, the unpacked contents, and where they end in the file."""
    if data[:2] != b"SC" or struct.unpack_from("<I", data, 2)[0] != VERSION:
        raise ValueError("not a version %d sprite file" % VERSION)
    header, at = sized(data, 8)
    packed = header.number(11)
    body = data[at:at + packed] if packed else data[at:]
    if body[:4] == zstandard.FRAME_HEADER:
        body = zstandard.ZstdDecompressor().decompressobj().decompress(body)
    return header, body, at + packed


def _chunks(header: Table, body: bytes) -> Iterator[Table | None]:
    at = header.number(8)
    for _ in range(CHUNKS):
        size = struct.unpack_from("<I", body, at)[0]
        yield root(body[at + 4:at + 4 + size]) if size else None
        at += 4 + size


def _textures(chunk: Table | None) -> list[str | bytes]:
    return [t.table(1).text(5) or t.table(1).raw(4) for t in chunk.tables(0)] if chunk else []


def texture_files(file: str, data: bytes) -> list[str]:
    """The asset names of the textures that are files of their own."""
    header, body, _ = _body(data)
    return [beside(file, t) for t in _textures([*_chunks(header, body)][-1]) if isinstance(t, str)]


def read_sprites(data: bytes) -> SpriteFile:
    header, body, end = _body(data)
    storage, _ = sized(body, 0)
    if banks_size := header.number(12):
        banks = read_banks(data[end:end + banks_size])
    else:
        banks = stored_banks(storage.tables(6), PRECISION[header.number(1)], PRECISION[header.number(0)])
    strings = storage.texts(0)
    names, _, shapes, clips, masks, textures = _chunks(header, body)

    elements = [e for e, in storage.structs(4, "H")]
    ids, refs = names.structs(0, "H"), names.structs(1, "I")
    return SpriteFile(
        exports={strings[ref]: id for (id,), (ref,) in zip(ids, refs)},
        shapes=_shapes(shapes, storage.raw(5)),
        clips={c.number(0, "H"): _clip(c, strings, elements, banks) for c in clips.tables(0)} if clips else {},
        masks={id: kind for id, kind in masks.structs(0, "HBx")} if masks else {},
        banks=banks,
        textures=_textures(textures),
    )
