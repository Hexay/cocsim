"""The optional download of the game's art for the viewer: python -m cocsim.art.fetch

It takes the sprite files that Town Hall 9 battles need from the game's public asset server and turns them into
`~/.cocsim/art/<version>/` on this computer. The art is Supercell's: it is for your own use, and never part of cocsim
(docs/viewer.md)."""
import argparse
import csv
import hashlib
import json
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from cocsim import content
from cocsim.download import SERVER, TIMEOUT_S, _get, decode

ATTACHMENTS = "base-attachments/"
HEADER = 256        # bytes that hold an attachment's own name
TRIES = 4


def folder(version: str = content.DEFAULT) -> Path:
    return content.home() / "art" / version


class Library:
    """The game's asset files by name, kept in `folder(version)/files` once downloaded."""

    def __init__(self, version: str):
        self.fingerprint = content.VERSIONS[version]
        self.files = folder(version) / "files"
        self.files.mkdir(parents=True, exist_ok=True)
        self.sums = {f["file"]: f["sha"] for f in json.loads(_get(self.fingerprint, "fingerprint.json"))["files"]}
        self.names = self._index()

    def _asset_name(self, attachment: str) -> str:
        request = urllib.request.Request("%s/%s/%s" % (SERVER, self.fingerprint, attachment),
                                         headers={"User-Agent": "cocsim", "Range": "bytes=0-%d" % (HEADER - 1)})
        for left in reversed(range(TRIES)):
            try:
                with urllib.request.urlopen(request, timeout=TIMEOUT_S) as reply:
                    head = reply.read(HEADER)
                return head[12:12 + int.from_bytes(head[8:12], "little")].decode().split(":/", 1)[-1]
            except OSError:
                if not left:
                    raise
                time.sleep(TRIES - left)
        raise AssertionError

    def _index(self) -> dict[str, str]:
        """Asset name -> the attachment that holds it. Only the attachments themselves say."""
        path = self.files / "names.json"
        if not path.is_file():
            attachments = [f for f in self.sums if f.startswith(ATTACHMENTS)]
            print("listing %d asset files, once (about a minute)" % len(attachments), flush=True)
            with ThreadPoolExecutor(16) as pool:
                path.write_text(json.dumps(dict(zip(pool.map(self._asset_name, attachments), attachments))))
        return json.loads(path.read_text())

    def get(self, asset: str) -> bytes:
        """The contents of an asset such as sc/buildings.sc or csv/animations.csv."""
        path = self.files / asset.replace("/", "__")
        if not path.is_file():
            file = self.names.get(asset, asset)
            blob = _get(self.fingerprint, file)
            if hashlib.sha1(blob).hexdigest() != self.sums[file]:
                raise ValueError("%s does not match its checksum" % asset)
            if file.startswith(ATTACHMENTS):
                blob = blob[int.from_bytes(blob[4:8], "little"):]
            path.write_bytes(decode(blob) if file.endswith(".csv") else blob)
        return path.read_bytes()


def animations(library: Library) -> dict[str, dict[str, dict]]:
    """animations.csv: {animation: {action: its first row}}. Every animation has its own header."""
    out, columns, actions = {}, [], {}
    for row in csv.reader(library.get("csv/animations.csv").decode().splitlines()):
        if row and row[0]:
            actions = out.setdefault(row[0], {})
            columns = []
        elif not columns:
            columns = row
        elif len(row) > 1 and row[1] and row[1] != "String":
            actions.setdefault(row[1], {k: v for k, v in zip(columns, row) if k and v})
    return out


def main():
    from cocsim.art import heroes, sounds
    from cocsim.art.cast import gather
    from cocsim.art.pack import Pack
    from cocsim.rl.army import ARMY
    from cocsim.rl.bases import load
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.parse_args()
    version = content.DEFAULT
    library = Library(version)
    pack = Pack(library)
    with content.using(version):
        moves = animations(library)
        cast = gather([b["base"] for split in ("train", "test") for b in load(split)], moves, pack.use)
        cast["heroes"] = heroes.gather([h["hero"] for h in ARMY["heroes"]], library, moves, pack)
        cast["sounds"] = sounds.gather(library, folder(version) / "sounds")
    pack.save(folder(version), cast)
    print("art saved to %s; it belongs to Supercell, so keep it to yourself" % folder(version))


if __name__ == "__main__":
    main()
