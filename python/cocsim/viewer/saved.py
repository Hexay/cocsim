"""The person's own villages and armies: one JSON file each in ~/.cocsim/own/, and never in the repository."""
import json
import re
from pathlib import Path

from cocsim import content

SHELVES = ("villages", "armies")
NAME = re.compile(r"\w[\w ().,'+-]{0,59}")


def folder() -> Path:
    return content.home() / "own"


def _file(shelf: str, name: str) -> Path:
    if shelf not in SHELVES or not NAME.fullmatch(name):
        raise ValueError("a name has up to 60 letters, digits and spaces")
    return folder() / shelf / (name + ".json")


def names(shelf: str) -> list[str]:
    return sorted(f.stem for f in (folder() / shelf).glob("*.json"))


def load(shelf: str, name: str) -> dict:
    file = _file(shelf, name)
    if not file.is_file():
        raise ValueError("%s is not among your %s" % (name, shelf))
    return json.loads(file.read_text())


def save(shelf: str, name: str, value: dict):
    file = _file(shelf, name)
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(json.dumps(value))


def delete(shelf: str, name: str):
    _file(shelf, name).unlink(missing_ok=True)
