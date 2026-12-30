"""The game's asset files, from its public server and then from this computer."""
import hashlib
import http.client
import json
import threading
import time
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import urlsplit

from cocsim import content
from cocsim.art.files import write_whole
from cocsim.download import SERVER, TIMEOUT_S, decode

ATTACHMENTS = "base-attachments/"
HEADER = 256        # bytes that hold an attachment's own name
LISTERS = 32        # connections for the many tiny requests of a listing
TRIES = 4

# called with what is being done and how much of all the work is done, from 0 to 1
Report = Callable[[str, float], None]


def folder(version: str = content.DEFAULT) -> Path:
    return content.home() / "art" / version


class Server:
    """Every thread keeps one connection: opening one takes longer than most of these files."""

    def __init__(self, fingerprint: str):
        self.fingerprint, self.kept = fingerprint, threading.local()

    def get(self, file: str, first: int | None = None) -> bytes:
        """The file, or only its first bytes."""
        for left in reversed(range(TRIES)):
            try:
                return self._ask(file, {"Range": "bytes=0-%d" % (first - 1)} if first else {})
            except (OSError, http.client.HTTPException) as e:
                self.kept.connection = None
                if not left:
                    raise OSError("%s can't be downloaded: %s" % (file, e or type(e).__name__)) from e
                time.sleep(TRIES - left)
        raise AssertionError

    def _ask(self, file: str, headers: dict) -> bytes:
        connection = getattr(self.kept, "connection", None)
        if connection is None:
            connection = self.kept.connection = http.client.HTTPSConnection(urlsplit(SERVER).netloc, timeout=TIMEOUT_S)
        connection.request("GET", "/%s/%s" % (self.fingerprint, file), headers={"User-Agent": "cocsim", **headers})
        reply = connection.getresponse()
        body = reply.read()
        if reply.status not in (200, 206):
            raise OSError("the server answered %d" % reply.status)
        return body


class Library:
    """The asset files by name, kept in `folder(version)/files` once downloaded."""

    def __init__(self, version: str, report: Report = lambda doing, share: None):
        self.server = Server(content.VERSIONS[version])
        self.files = folder(version) / "files"
        self.files.mkdir(parents=True, exist_ok=True)
        manifest = json.loads(self._kept("manifest.json", lambda: self.server.get("fingerprint.json")))
        self.sums = {f["file"]: f["sha"] for f in manifest["files"]}
        self.names = json.loads(self._kept("names.json", lambda: json.dumps(self._listing(report))))

    def _kept(self, name: str, make: Callable[[], bytes | str]) -> bytes:
        path = self.files / name
        if not path.is_file():
            write_whole(path, make())
        return path.read_bytes()

    def _asset_name(self, attachment: str) -> str:
        head = self.server.get(attachment, HEADER)
        return head[12:12 + int.from_bytes(head[8:12], "little")].decode().split(":/", 1)[-1]

    def _listing(self, report: Report) -> dict[str, str]:
        """Asset name -> the attachment that holds it. Only the attachments themselves say."""
        report("Listing the game's files", 0)
        attachments = [f for f in self.sums if f.startswith(ATTACHMENTS)]
        with ThreadPoolExecutor(LISTERS) as pool:
            return dict(zip(pool.map(self._asset_name, attachments), attachments))

    def get(self, asset: str) -> bytes:
        """The contents of an asset such as sc/buildings.sc or csv/animations.csv."""
        return self._kept(asset.replace("/", "__"), lambda: self._download(asset))

    def _download(self, asset: str) -> bytes:
        file = self.names.get(asset, asset)
        blob = self.server.get(file)
        if hashlib.sha1(blob).hexdigest() != self.sums[file]:
            raise ValueError("%s does not match its checksum" % asset)
        if file.startswith(ATTACHMENTS):
            blob = blob[int.from_bytes(blob[4:8], "little"):]
        return decode(blob) if file.endswith(".csv") else blob
