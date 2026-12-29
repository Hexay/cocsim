"""What the names inside the game's building clips mean for a battle.

A child clip's name says what picks its frame: where the weapon points, how full the storage is, or, for a weapon drawn in
one direction (d1, d2, ...), its last shot. A frame's label says which state of the building starts there."""
import re

AIMED = {"turret", "turret_sector", "base_sector", "ammo"}
FULL_CIRCLE = range(360, 366)           # frames of a clip with one per degree; some have a few to spare
SHOT = re.compile(r"d\d+")
ASLEEP = ("idle", "idle_start", "deactive_idle")
AWAKE = ("battleidle", "battleidle_start", "attack_idle", "active_idle")
FIRE = ("attack", "attack_start")


def role(name: str, frames: int) -> str | None:
    """What picks the frame of the child called `name`, which has `frames`: "aim", "full", "fire" or None for time."""
    if name in AIMED and frames in FULL_CIRCLE:
        return "aim"
    if name == "resource":
        return "full"
    return "fire" if SHOT.fullmatch(name) else None


def _span(marks: dict[str, int], count: int, starts: tuple[str, ...]) -> list[int] | None:
    start = next((s for s in starts if s in marks), None)
    if start is None:
        return None
    begin = marks[start]
    if start.endswith("_start"):
        end = marks.get(start.removesuffix("start") + "end", count)
    else:
        end = min((m for m in marks.values() if m > begin), default=count)
    return [begin, max(end, begin + 1)]


def states(labels: list[str]) -> dict[str, list[int]]:
    """{"asleep", "awake", "fire": [first frame, the one after the last]}, empty for a clip without such labels."""
    marks = {}
    for i, label in enumerate(labels):
        if label:
            marks.setdefault(label, i)
    spans = {name: span for name, starts in (("asleep", ASLEEP), ("awake", AWAKE), ("fire", FIRE))
             if (span := _span(marks, len(labels), starts))}
    if "asleep" not in spans:
        return {}
    if "fire" in spans and marks.get("load_start", 0) > spans["fire"][0]:
        spans["fire"][1] = marks.get("load_end", len(labels))
    return spans
