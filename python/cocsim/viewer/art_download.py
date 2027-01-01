"""The download of the game's art (cocsim.art.fetch), which starts with the viewer and can be stopped there."""
import importlib.util
import json
import shutil
import subprocess
import sys
import threading
from pathlib import Path

from cocsim.art.fetch import FORMAT, format_of

FETCH = [sys.executable, "-m", "cocsim.art.fetch", "--json"]
NEEDS = ("flatbuffers", "numpy", "PIL", "texture2ddecoder", "zstandard")
ROOM = 3_000_000_000     # free bytes it starts by itself with; it fills 2.1 GB
PATIENCE_S = 5      # for the download to clean up after itself


class ArtDownload:
    """It runs in a process of its own: ten minutes of decoding pictures would make battles stutter."""

    def __init__(self, folder: Path, command: list[str] = FETCH):
        self.folder, self.command = folder, command
        self.stopped = folder.parent / "stopped"        # there once a person stopped it
        self.lock = threading.Lock()
        self.process, self.at, self.error = None, {}, None

    def status(self) -> dict:
        """{"type": "running", "doing", "share"}, {"type": "failed", "error"}, {"type": "absent", "begun"}, or only a type:
        "ready", or "unavailable" when packages are missing."""
        with self.lock:
            if self.process:
                return {"type": "running", **self.at}
            if (self.folder / "index.json").is_file():
                return {"type": "ready"}
            if self.error:
                return {"type": "failed", "error": self.error}
            if not self._has_needs():
                return {"type": "unavailable"}
            return {"type": "absent", "begun": self.folder.is_dir()}

    def change(self, do: str) -> dict:
        """`do`: "start" or "stop"."""
        {"start": self._start, "stop": self._stop}[do]()
        return self.status()

    def prepare(self, wanted: bool = True) -> bool:
        """Draws again what an older cocsim drew differently, from the files that are here. Without any art, downloads it if
        it is `wanted`, nobody stopped that before and there is room. Whether it downloads."""
        kind = self.status()["type"]
        if kind == "ready" and format_of(self.folder) < FORMAT and self._has_needs():
            self._launch()
        if kind != "absent" or not wanted or self.stopped.exists() or not self._has_room():
            return False
        self._launch()
        return True

    def _has_room(self) -> bool:
        there = next(p for p in self.folder.absolute().parents if p.is_dir())
        return shutil.disk_usage(there).free > ROOM

    @staticmethod
    def _has_needs() -> bool:
        return all(importlib.util.find_spec(name) for name in NEEDS)

    def _start(self):
        self.stopped.unlink(missing_ok=True)
        if self.status()["type"] in ("absent", "failed"):
            self._launch()

    def _launch(self):
        with self.lock:
            if self.process:
                return
            self.error, self.at = None, {"doing": "Starting", "share": 0}
            self.process = subprocess.Popen(self.command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            threading.Thread(target=self._follow, args=(self.process,), daemon=True).start()

    def _follow(self, process):
        said = ""
        for line in process.stdout:
            if line.startswith("{"):
                self.at = json.loads(line)
            else:
                said = line.strip() or said
        code = process.wait()
        with self.lock:
            if self.process is process:
                self.process, self.error = None, (said or "it ended early") if code else None

    def _stop(self):
        with self.lock:
            process, self.process = self.process, None
        if process:
            self.stopped.parent.mkdir(parents=True, exist_ok=True)
            self.stopped.touch()
            process.terminate()
            try:
                process.wait(PATIENCE_S)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
