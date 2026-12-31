"""Copies of the large images at half their size, for phones: they show the art at that size or less, and opening a whole
image takes them four times as long."""
import io
import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

from cocsim.art.files import write_whole

LARGE = 1_000_000       # pixels
ENDING = ".half.png"
AT_ONCE = 4


def halved(image: Image.Image) -> Image.Image:
    """Every pixel is the middle of four, as viewer/src/pages.ts does it."""
    wide, high = image.size
    even = Image.new("RGBA", (wide + wide % 2, high + high % 2))
    even.paste(image)
    # band by band: the colors are already multiplied by the alpha, which Pillow would do once more
    return Image.merge("RGBA", [band.reduce(2) for band in even.split()])


def _save(whole: Path) -> bool:
    """Whether an image is large. Its copy is made unless there is one that is newer."""
    with Image.open(whole) as image:
        if image.width * image.height < LARGE:
            return False
        copy = whole.with_name(whole.name.removesuffix(".png") + ENDING)
        if not copy.is_file() or copy.stat().st_mtime < whole.stat().st_mtime:
            out = io.BytesIO()
            halved(image.convert("RGBA")).save(out, "PNG", compress_level=1)
            write_whole(copy, out.getvalue())
    return True


def save_halves(folder: Path, names: list[str]) -> list[str]:
    """Those of the parts in `folder` that have a copy at half the size, made here where it is missing."""
    with ThreadPoolExecutor(min(AT_ONCE, os.cpu_count() or 1)) as pool:
        large = pool.map(lambda name: _save(folder / (name + ".png")), names)
        return [name for name, is_large in zip(names, large) if is_large]
