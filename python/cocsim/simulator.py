"""Battles from Python: `Simulator(version).run(battle)`."""
import json
from dataclasses import dataclass, field

from cocsim import _native, content
from cocsim.errors import Unsupported
from cocsim.replay.build import FIRST_SUB, SUB_MS, to_doc
from cocsim.replay.inputs import native_input
from cocsim.replay.split import to_scenario
from cocsim.session import Session
from cocsim.tables import build_tables

DEFAULT_SEED = 1


@dataclass(frozen=True)
class Result:
    stars: int
    percent: int
    town_hall: bool     # destroyed
    seconds: float      # from the first sub-step to the end of the battle
    ended_by: str       # "destroyed", "spent", "surrender" or "time"
    raw: dict = field(repr=False)       # the simulator's whole answer, with "trace" and "digest" when asked for


def document(battle: dict) -> dict:
    """A replay document as it is, or the one a scenario {"base", "army", "plan"} describes."""
    if "level" in battle:
        return battle
    missing = [k for k in ("base", "army", "plan") if k not in battle]
    if missing:
        raise ValueError("neither a replay document nor a scenario: no " + ", ".join(missing))
    return to_doc(battle["base"], battle["army"], battle["plan"])


class Simulator:
    """Battles on one content version's tables. `run` holds no state and releases the GIL: share one between threads."""

    def __init__(self, version: str = content.DEFAULT):
        self.version = version
        with content.using(version):
            self._tables = _native.Tables(json.dumps(build_tables()))

    def run(self, battle: dict, *, trace: bool = False, digest: bool = False) -> Result:
        """Plays a scenario or a replay document. Raises `Unsupported` rather than return an approximate result."""
        with content.using(self.version):
            text = json.dumps(native_input(document(battle)))
        try:
            out = json.loads(self._tables.run(text, trace=trace, digest=digest))
        except RuntimeError as e:
            raise Unsupported(str(e)) from None
        # work left out of a battle that still ended: "stops" while it ran, "setup" while the village was built
        left_out = [*out["setup"], *out["stops"]]
        if out["hard_stop"] or left_out or not out["over"]:
            raise Unsupported(str(out["hard_stop"] or "; ".join(left_out) or "the battle did not end"))
        end, why = out["over"]
        r = out["result"]
        return Result(r["stars"], r["pct"], r["town_hall"], end * SUB_MS / 1000, why, out)

    def opening(self, battle: dict) -> tuple[dict, int]:
        """The replay document of an interactive battle, and the sub-step it starts at (`reset`)."""
        with content.using(self.version):
            if "level" in battle:
                return battle, 0
            battle = {**battle, "plan": battle.get("plan") or {"seed": DEFAULT_SEED}}
            return document(battle), battle["plan"].get("first_sub", FIRST_SUB)

    def reset(self, battle: dict, *, digest: bool = False) -> Session:
        """An interactive battle (session.py). A scenario needs no plan and starts where its first tap would fall; a
        replay document starts at sub-step 0. The battle's own commands, if any, still run at their times."""
        doc, start = self.opening(battle)
        with content.using(self.version):
            return Session(self._tables, doc, start, digest)

    def scenario(self, replay: dict) -> dict:
        """A replay document as a scenario, to edit and run."""
        with content.using(self.version):
            return to_scenario(replay)
