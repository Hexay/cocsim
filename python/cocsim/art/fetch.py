"""The optional download of the game's art for the viewer: python -m cocsim.art.fetch, or the button in the viewer.

It takes the files that battles need, about 380 MB, from the game's public asset server and turns them into
`~/.cocsim/art/<version>/` on this computer. The art is Supercell's: it is for your own use, and never part of cocsim
(docs/viewer.md). Run it again to go on after a stop."""
import argparse
import json
import os
from pathlib import Path

from cocsim import content
from cocsim.art.files import write_whole
from cocsim.art.library import Library, Report, folder

FORMAT = 4          # of the parts; index.json says which one they have
# what each format changed: beginnings of the parts' names, and in format `MODELS` the 3D models
CHANGED = {2: ("effects", "shots/", "buildings/Builders Hut-", "buildings/BOBs Hut-"), 3: ("buildings/Wall-",)}
MODELS = 4
LISTED = 0.05       # how much of the work is done once the files are listed


def format_of(target: Path) -> int | None:
    """The format of the parts in an art folder, None before they are all there."""
    index = target / "index.json"
    return json.loads(index.read_text()).get("format", 1) if index.is_file() else None


def fetch(report: Report, only: str = "") -> tuple[int, int, list[str]]:
    """How many parts are there, of how many, and those that can't be read. `only`: parts whose name starts with it."""
    from cocsim.art import sounds
    from cocsim.art.build import build
    from cocsim.art.catalogue import animations, catalogue, models
    from cocsim.art.halves import save_halves
    version = content.DEFAULT
    library, target = Library(version, report), folder(version)
    with content.using(version):
        parts, units = catalogue(library, animations(library))
        heard = sounds.wanted(library)
        had = format_of(target) or FORMAT
        changed = tuple(name for f, names in CHANGED.items() if f > had for name in names)
        if had < MODELS:
            changed += models(parts)
        failed = build(library, version, {n: b for n, b in parts.items() if n.startswith(only)}, sounds.files(heard),
                       target / "parts", lambda doing, share: report(doing, LISTED + (1 - LISTED) * share), changed)
        index = sounds.save(library, heard, target / "sounds")
    saved = [n for n in parts if (target / "parts" / (n + ".json")).is_file()]
    # the viewer asks for files by "version", so that browsers can keep them
    index = {"format": FORMAT, "version": "%s-%d" % (version, FORMAT), "parts": saved,
             "halves": save_halves(target / "parts", saved), "units": units, "sounds": index}
    write_whole(target / "index.json", json.dumps(index, separators=(",", ":")))
    return len(saved), len(parts), failed


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--only", default="", help="parts whose name starts with this, such as units/")
    ap.add_argument("--json", action="store_true", help='for the viewer: a line {"doing", "share"} at every step')
    a = ap.parse_args()
    if a.json and hasattr(os, "nice"):
        os.nice(10)
    said = None

    def report(doing: str, share: float):
        nonlocal said
        line = json.dumps({"doing": doing, "share": round(share, 2)}) if a.json else "%3d%%  %s" % (share * 100, doing)
        if line != said:
            print(line, flush=True)
        said = line
    saved, total, failed = fetch(report, a.only)
    print("%d of %d parts saved to %s; the art belongs to Supercell, so keep it to yourself" % (saved, total, folder()))
    if failed:
        print("%d can't be read:" % len(failed), *failed, sep="\n  ")


if __name__ == "__main__":
    main()
