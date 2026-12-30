"""The download of the game's art (cocsim.art.fetch), started and stopped from the viewer."""
import importlib.util
import json
import subprocess
import sys
import threading
from pathlib import Path

FETCH = [sys.executable, "-m", "cocsim.art.fetch", "--json"]
NEEDS = ("flatbuffers", "numpy", "PIL", "texture2ddecoder", "zstandard")
PATIENCE_S = 5      # for the download to clean up after itself


class ArtDownload:
    """It runs in a process of its own: ten minutes of decoding pictures would make battles stutter."""

    def __init__(self, folder: Path, command: list[str] = FETCH):
        self.folder, self.command = folder, command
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
            if not all(importlib.util.find_spec(name) for name in NEEDS):
                return {"type": "unavailable"}
            return {"type": "absent", "begun": self.folder.is_dir()}

    def change(self, do: str) -> dict:
        """`do`: "start" or "stop"."""
        {"start": self._start, "stop": self._stop}[do]()
        return self.status()

    def _start(self):
        if self.status()["type"] not in ("absent", "failed"):
            return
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
            process.terminate()
            try:
                process.wait(PATIENCE_S)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
