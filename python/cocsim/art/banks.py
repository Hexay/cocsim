"""The transforms of a sprite file's animations: matrices and colors, and which part stands where in each frame.

The layout is the one documented by SupercellFlash (MIT, https://github.com/sc-workshop/SupercellFlash).
"""
import struct
from dataclasses import dataclass

import zstandard

from cocsim.art.flat import Table, sized

NONE = 0xFFFF
SCALE, MOVE = 1024.0, 20.0
# deltas of one matrix: flag -> (words used, ((field, bits, shift), ...)), fields a b c d tx ty
PACKED = {
    1: (2, ((4, 14, 4), (5, 14, 18))),
    2: (2, ((0, 7, 4), (3, 7, 11), (4, 7, 18), (5, 7, 25))),
    3: (3, ((0, 11, 4), (3, 11, 15), (4, 11, 26), (5, 11, 37))),
    5: (3, ((0, 7, 4), (1, 7, 11), (2, 7, 18), (3, 7, 25), (4, 8, 32), (5, 8, 40))),
    6: (4, ((0, 10, 4), (1, 10, 14), (2, 10, 24), (3, 10, 34), (4, 10, 44), (5, 10, 54))),
    7: (5, ((0, 12, 4), (1, 12, 16), (2, 12, 28), (3, 12, 40), (4, 14, 52), (5, 14, 66))),
}


@dataclass
class Bank:
    matrices: list[tuple]   # a, b, c, d, x, y
    colors: list[tuple]     # multiply r, g, b, alpha, add r, g, b
    clips: bytes


def _signed(value: int, bits: int, shift: int = 0) -> int:
    value = value >> shift & (1 << bits) - 1
    return value - (1 << bits) if value >> bits - 1 else value


def _scaled(m) -> tuple:
    a, b, c, d, x, y = (_signed(v, 16) for v in m)
    return a / SCALE, b / SCALE, c / SCALE, d / SCALE, x / MOVE, y / MOVE


def _block(words: tuple, entry: int, count: int) -> list[tuple]:
    """Up to 16 matrices, each a change to the one before it."""
    at, base = entry >> 13, (entry & 0x1FFF) * 6
    now, out = list(words[base:base + 6]), []
    for _ in range(count):
        flags = words[at]
        if flags & 3 == 0:
            now[4] += _signed(flags, 7, 2)
            now[5] += _signed(flags, 7, 9)
            at += 1
        elif flags & 15 == 15:
            now = [v + w for v, w in zip(now, words[at + 1:at + 7])]
            at += 7
        else:
            used, fields = PACKED[flags & 15]
            packed = sum(w << 16 * i for i, w in enumerate(words[at:at + used]))
            for field, bits, shift in fields:
                now[field] += _signed(packed, bits, shift)
            at += used
        out.append(_scaled(now))
    return out


def _bank(row: Table, data: bytes) -> Bank:
    blocks, short_words, shorts, floats, colors = (row.number(i) for i in (4, 5, 6, 7, 8))
    plain = shorts + floats
    count = min(max(plain, blocks * 16), NONE)
    entries_at = floats * 24
    words_at = entries_at + blocks * 4
    words = struct.unpack_from("<%dH" % ((len(data) - words_at) // 2), data, words_at)
    matrices = list(struct.iter_unpack("<6f", data[:entries_at]))
    matrices += [_scaled(words[6 * i:6 * i + 6]) for i in range(shorts)]
    entries = struct.unpack_from("<%di" % blocks, data, entries_at)
    for i in range(plain, count, 16):
        matrices += _block(words, entries[i >> 4], min(16, count - i))
    colors_at = words_at + short_words * 2
    clips_at = row.number(9)
    return Bank(matrices, list(struct.iter_unpack("<7B", data[colors_at:colors_at + 7 * colors])),
                data[clips_at:clips_at + row.number(10)])


def read_banks(data: bytes) -> dict[int, Bank]:
    top, start = sized(data, 0)
    banks = {}
    for row in top.tables(0):
        at = start + row.number(1)
        blob = zstandard.ZstdDecompressor().decompress(data[at:at + row.number(2)], max_output_size=row.number(3))
        banks[row.number(0)] = _bank(row, blob)
    return banks


def stored_banks(rows: list[Table], scale: float, move: float) -> dict[int, Bank]:
    """The banks of a file that keeps them, unpacked, in its main section."""
    by = (scale,) * 4 + (move,) * 2
    return {i: Bank(row.structs(0, "6f") or [tuple(v / s for v, s in zip(m, by)) for m in row.structs(2, "6h")],
                    row.structs(1, "7B"), b"") for i, row in enumerate(rows)}


def _unpacked(old: tuple, new: tuple) -> list[int]:
    """The numbers of one frame: a list of changes, `new`, to an earlier frame's numbers, `old`."""
    out, at, i, literal = [], 0, 0, 0
    while i < len(new):
        part, copied = old[at:at + 3], literal & 1
        literal >>= 1
        if copied:
            out += part
            at += 3
            continue
        word = new[i]
        i += 1
        kind = word & 7
        if word & 3 == 0:
            after = old[at + 3:at + 6]
            out += (part[0], part[1] + _signed(word, 7, 2), part[2], after[0], after[1] + _signed(word, 7, 9), after[2])
            at += 6
            literal >>= 1
        elif kind == 6:
            at += 3 * _signed(word, 13, 3)
        elif kind == 7:
            out += (word >> 3 & 0xFFF, new[i], new[i + 1])
            i += 2
            at += 3 * (word >> 15)
        else:
            if kind == 1:
                part = part[0], part[1] + _signed(word, 13, 3), part[2]
            elif kind == 2:
                part = part[0], part[1] + _signed(word, 4, 3), part[2] + _signed(word, 9, 7)
            elif kind == 3:
                part = part[0], part[1] + new[i], part[2] + _signed(word, 13, 3)
                i += 1
            else:
                literal = word >> 3
            out += part
            at += 3
    while literal:
        out += old[at:at + 3]
        at += 3
        literal >>= 1
    return out


def read_frames(clips: bytes, offset: int, count: int) -> list[list[tuple]]:
    """Per frame, its (child, matrix, color) in drawing order."""
    frames = []
    for frame in range(count):
        at, start, end = struct.unpack_from("<iHH", clips, offset + 8 + 8 * frame)
        at += offset
        old = struct.unpack_from("<%dH" % ((len(clips) - at) // 2), clips, at) if start else ()
        new = struct.unpack_from("<%dH" % (end - start), clips, at + 2 * start)
        numbers = [n & NONE for n in (_unpacked(old, new) if start else new)]
        frames.append(list(zip(*[iter(numbers)] * 3)))
    return frames
