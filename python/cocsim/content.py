"""The game's tables, one folder per content version: `~/.cocsim/<version>/` (or `$COCSIM_HOME`), filled by
`cocsim fetch`. Code that reads tables runs inside `using(version)`."""
import contextlib
import contextvars
import functools
import json
import os
from pathlib import Path

from cocsim.csv_table import load_table

# content version -> the fingerprint its files are published under
VERSIONS = {
    "19.32.12": "a60f51fc5ae40da2efc9663fc54e82bdc5d623e5",
    "19.32.26": "283803f6c6aa8a9cccce5f59590720401357a1cc",
}
DEFAULT = "19.32.26"

# tables without a GlobalID column: the id is base + row
ROW_IDS = {"heroes": 28_000_000, "pets": 73_000_000, "special_abilities": 86_000_000, "character_items": 90_000_000,
           "hero_flags": 94_000_000, "seasonal_defense": 101_000_000, "seasonal_defense_modules": 102_000_000,
           "seasonal_defense_archetypes": 103_000_000}

_active = contextvars.ContextVar("cocsim_content", default=DEFAULT)


class MissingTables(FileNotFoundError):
    """The content version has not been fetched."""


def home() -> Path:
    return Path(os.environ.get("COCSIM_HOME") or Path.home() / ".cocsim")


def folder(version: str) -> Path:
    return _folder(os.environ.get("COCSIM_HOME"), version)


@functools.lru_cache(maxsize=None)
def _folder(_home: str | None, version: str) -> Path:
    """The same object every time: a path is slow to make and to hash, and tables are looked up by it."""
    return home() / version


@functools.lru_cache(maxsize=None)
def _file(folder: Path, table: str) -> Path:
    return folder / "logic" / (table + ".csv")


def active() -> str:
    return _active.get()


@contextlib.contextmanager
def using(version: str):
    if not (folder(version) / "logic").is_dir():
        raise MissingTables("no game tables for content %s in %s; run: cocsim fetch %s" % (version, home(), version))
    token = _active.set(version)
    try:
        yield version
    finally:
        _active.reset(token)


@functools.lru_cache(maxsize=None)
def _table(path: Path):
    return load_table(path)


def table(name: str):
    """{entity: [level row, ...]} of a logic table at the active version; shared, do not mutate."""
    return _table(_file(folder(active()), name))


def has_table(name: str) -> bool:
    return _file(folder(active()), name).is_file()


def per_version(fn):
    """Cache a function of the active tables, apart for every version."""
    @functools.lru_cache(maxsize=None)
    def cached(_folder, *args):
        return fn(*args)

    @functools.wraps(fn)
    def wrapper(*args):
        return cached(folder(active()), *args)
    return wrapper


def server_globals() -> dict:
    """The server's own settings (globals.json) at the active version."""
    return json.loads((folder(active()) / "globals.json").read_text(encoding="utf-8"))


@functools.lru_cache(maxsize=None)
def _names(path: Path, base: int | None):
    rows = _table(path)
    if base is not None:
        return {base + i: name for i, name in enumerate(rows)}
    return {levels[0]["GlobalID"]: name for name, levels in rows.items() if isinstance(levels[0].get("GlobalID"), int)}


def names(name: str) -> dict[int, str]:
    """{GlobalID: entity name} of a logic table."""
    return _names(_file(folder(active()), name), ROW_IDS.get(name))


@per_version
def ids(name: str) -> dict[str, int]:
    """{entity name: GlobalID}, the first id when a name repeats; shared, do not mutate."""
    out: dict[str, int] = {}
    for gid, entity in names(name).items():
        out.setdefault(entity, gid)
    return out
