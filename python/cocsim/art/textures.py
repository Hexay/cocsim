"""Reads the game's textures into RGBA pixels, whose colors are already multiplied by their alpha."""
import struct

import numpy as np
import texture2ddecoder
import zstandard

from cocsim.art.flat import sized

RGBA8 = 70
ALIGNED = 16    # where pixels that are not compressed start
# Metal's numbers for the ASTC formats: linear from 204, sRGB from 186
BLOCKS = {18 * linear + 186 + i: block for linear in (0, 1)
          for i, block in {0: (4, 4), 1: (5, 4), 2: (5, 5), 3: (6, 5), 4: (6, 6), 6: (8, 5), 7: (8, 6), 8: (8, 8),
                           9: (10, 5), 10: (10, 6), 11: (10, 8), 12: (10, 10), 13: (12, 10), 14: (12, 12)}.items()}


def read_texture(data: bytes) -> np.ndarray:
    """An .sctx file as height x width x RGBA."""
    header, at = sized(data, 0)
    at += 4 + struct.unpack_from("<I", data, at)[0]     # the list of smaller versions
    kind, width, height, pixels = header.number(1), header.number(2, "H"), header.number(3, "H"), data[at:]
    if pixels[:4] == zstandard.FRAME_HEADER:
        pixels = zstandard.ZstdDecompressor().decompressobj().decompress(pixels)
    else:
        pixels = pixels[-at % ALIGNED:]
    if kind == RGBA8:
        return np.frombuffer(pixels, np.uint8, width * height * 4).reshape(height, width, 4)
    if kind not in BLOCKS:
        raise ValueError("unknown pixel format %d" % kind)
    across, down = BLOCKS[kind]
    size = -(-width // across) * -(-height // down) * 16
    bgra = texture2ddecoder.decode_astc(pixels[:size], width, height, across, down)
    return np.frombuffer(bgra, np.uint8).reshape(height, width, 4)[..., [2, 1, 0, 3]]
