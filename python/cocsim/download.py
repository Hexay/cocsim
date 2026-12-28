"""Download a content version's tables from the game's public asset server into `content.home()`. Every file is checked
against the SHA-1 the version's manifest lists for it."""
import hashlib
import json
import lzma
import shutil
import tempfile
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from cocsim import content

SERVER = "https://game-assets.clashofclans.com"
TIMEOUT_S = 60
SIGNATURE = b"Sig:"
SIGNATURE_LEN = 4 + 64


def decode(blob: bytes) -> bytes:
    """A published CSV as plain text: an optional signature, then LZMA whose header holds a 4-byte size, not 8."""
    if blob.startswith(SIGNATURE):
        blob = blob[SIGNATURE_LEN:]
    if blob[:1] != b"\x5d":
        return blob
    return lzma.decompress(blob[:9] + bytes(4) + blob[9:], format=lzma.FORMAT_ALONE)


def _get(fingerprint: str, name: str) -> bytes:
    request = urllib.request.Request("%s/%s/%s" % (SERVER, fingerprint, name), headers={"User-Agent": "cocsim"})
    with urllib.request.urlopen(request, timeout=TIMEOUT_S) as reply:
        return reply.read()


def fetch(version: str = content.DEFAULT, fingerprint: str | None = None, force: bool = False) -> Path:
    """The folder of `version`'s tables, downloaded unless it is there. `fingerprint`: for a version not in
    `content.VERSIONS`."""
    out = content.folder(version)
    if (out / "logic").is_dir() and not force:
        return out
    fingerprint = fingerprint or content.VERSIONS.get(version)
    if not fingerprint:
        raise ValueError("unknown content version %s (known: %s); pass its fingerprint" % (version, ", ".join(content.VERSIONS)))
    manifest = json.loads(_get(fingerprint, "fingerprint.json"))
    if manifest["version"] != version:
        raise ValueError("fingerprint %s is content %s, not %s" % (fingerprint, manifest["version"], version))
    wanted = [f for f in manifest["files"] if f["file"].startswith("logic/") and f["file"].endswith(".csv")
              or f["file"] == "globals.json"]
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        def one(entry):
            blob = _get(fingerprint, entry["file"])
            if hashlib.sha1(blob).hexdigest() != entry["sha"]:
                raise ValueError("%s does not match its checksum" % entry["file"])
            path = Path(tmp) / "new" / entry["file"]
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(decode(blob))
        with ThreadPoolExecutor(8) as pool:
            list(pool.map(one, wanted))
        if out.exists():
            shutil.rmtree(out)
        (Path(tmp) / "new").rename(out)
    return out
