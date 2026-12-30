"""Builds the parts while their files are still coming in: threads download, processes draw what has all its files."""
import json
import multiprocessing
import os
import re
import threading
from collections.abc import Iterable
from concurrent.futures import FIRST_COMPLETED, ProcessPoolExecutor, ThreadPoolExecutor, wait
from pathlib import Path

from cocsim import content
from cocsim.art.catalogue import animations, catalogue
from cocsim.art.files import write_whole
from cocsim.art.library import Library, Report
from cocsim.art.parts import Part, Sources
from cocsim.art.sprites import texture_files

CONNECTIONS = 12
CHUNK = 12              # parts a process draws at a time; neighbours share textures
PROCESS_MB = 700        # what a process may need
MOST_PROCESSES = 8
UNREADABLE = (KeyError, ValueError, IndexError, StopIteration)

_mine = {}              # a drawing process's own parts and sources


class Asked:
    """Stands in for a Part to learn which files a builder wants."""

    def __init__(self):
        self.files, self.clips, self.shapes = {}, {}, {}

    def use(self, file, export):
        if file and export:
            self.files[file] = True

    def file(self, name):
        self.files[name] = True
        return b""


def files_of(builder) -> frozenset[str]:
    asked = Asked()
    try:
        builder(asked)
    except Exception:       # it got no contents, and has named its files by then
        pass
    return frozenset(asked.files)


def _processes() -> int:
    try:
        free = int(re.search(r"MemAvailable:\s+(\d+)", Path("/proc/meminfo").read_text())[1]) // 1024
    except (OSError, TypeError):
        free = 4 * PROCESS_MB
    return max(1, min((os.cpu_count() or 2) // 2, free // PROCESS_MB, MOST_PROCESSES))


def _end_with_parent():
    multiprocessing.parent_process().join()
    os._exit(1)


def _begin(version: str):
    threading.Thread(target=_end_with_parent, daemon=True).start()
    content.using(version).__enter__()      # for as long as the process lives
    library = Library(version)
    _mine["parts"], _mine["sources"] = catalogue(library, animations(library))[0], Sources(library)


def _draw(names: list[str], target: Path) -> tuple[list[str], list[str]]:
    """Writes these parts. Returns those that the files hold nothing for, and those that can't be read."""
    nothing, failed = [], []
    for name in names:
        try:
            part = Part(_mine["sources"])
            entry = _mine["parts"][name](part)
            if entry is None:
                nothing.append(name)
            else:
                part.save(target / name, entry)
        except UNREADABLE as e:
            failed.append("%s: %s %s" % (name, type(e).__name__, e))
    return nothing, failed


class _Work:
    """What is still to be downloaded and drawn."""

    def __init__(self, library: Library, builders: dict, others: Iterable[str], target: Path, net, cpu):
        self.library, self.target, self.net, self.cpu = library, target, net, cpu
        self.groups = {}
        for name, builder in builders.items():
            self.groups.setdefault(files_of(builder), []).append(name)
        self.coming, self.drawing = {}, {}
        self.asked, self.here, self.textures = set(), set(), {}
        self.drawn, self.nothing, self.failed = 0, [], []
        for files in sorted(self.groups, key=lambda g: -len(self.groups[g])):
            self._want(files)
        self._want(others)
        self._start_drawing()

    def _want(self, files: Iterable[str]):
        for file in sorted(set(files) - self.asked):
            self.asked.add(file)
            self.coming[self.net.submit(self._download, file)] = file

    def _download(self, file: str) -> list[str]:
        """The files that this one needs in turn."""
        data = self.library.get(file)
        return texture_files(file, data) if file.endswith(".sc") else []

    def _is_here(self, file: str) -> bool:
        return file in self.here and self.here.issuperset(self.textures[file])

    def _start_drawing(self):
        for files in [g for g in self.groups if all(map(self._is_here, g))]:
            names = self.groups.pop(files)
            for at in range(0, len(names), CHUNK):
                some = names[at:at + CHUNK]
                self.drawing[self.cpu.submit(_draw, some, self.target)] = len(some)

    def step(self) -> bool:
        """Waits for anything to be done and starts what that allows. False once there is nothing left."""
        if not self.coming and not self.drawing:
            return False
        for done in wait([*self.coming, *self.drawing], return_when=FIRST_COMPLETED).done:
            if done in self.coming:
                file = self.coming.pop(done)
                self.textures[file] = done.result()
                self.here.add(file)
                self._want(self.textures[file])
            else:
                self.drawn += self.drawing.pop(done)
                nothing, failed = done.result()
                self.nothing += nothing
                self.failed += failed
        self._start_drawing()
        return True


def build(library: Library, version: str, parts: dict, others: Iterable[str], target: Path, report: Report,
          again: tuple[str, ...] = ()) -> list[str]:
    """Writes the parts that are not there yet and downloads the `others`. Returns the parts that can't be read.
    `again`: beginnings of the names of parts to write even so."""
    target.mkdir(exist_ok=True)
    empty = target / "empty.json"
    nothing = set(json.loads(empty.read_text())) if empty.is_file() else set()
    missing = {n: b for n, b in parts.items()
               if n not in nothing and (n.startswith(again) or not (target / (n + ".json")).is_file())}
    net = ThreadPoolExecutor(CONNECTIONS)
    cpu = ProcessPoolExecutor(_processes(), multiprocessing.get_context("spawn"), _begin, (version,))
    try:
        work, share = _Work(library, missing, others, target, net, cpu), 0.0
        while work.step():
            files, drawn = len(work.here) / len(work.asked), work.drawn / max(len(missing), 1)
            share = max(share, (files + drawn) / 2)     # files that turn out to be needed must not take it back
            report("Getting the pictures and sounds", share)
    finally:
        net.shutdown(cancel_futures=True)
        cpu.shutdown(cancel_futures=True)
    write_whole(empty, json.dumps(sorted(nothing | set(work.nothing))))
    return work.failed
