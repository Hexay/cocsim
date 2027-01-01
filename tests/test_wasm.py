"""The WebAssembly build must play the battles of the native one: equal digests. $COCSIM_WASM names the built module."""
import json
import os
import subprocess
from pathlib import Path

import pytest
from cocsim import content
from cocsim.export import export
from conftest import EXAMPLE
from test_mixed import Mixer

BATTLES = 5


@pytest.fixture(scope="module")
def wasm():
    path = os.environ.get("COCSIM_WASM")
    if not path:
        pytest.skip("no $COCSIM_WASM; see docs/wasm.md")
    return Path(path).resolve()


def test_same_battles(simulator, wasm, tmp_path):
    example = json.loads(EXAMPLE.read_text())
    with content.using(simulator.version):
        mixer = Mixer(example)
        battles = [example, *(mixer.battle(seed) for seed in range(BATTLES))]
    files = [export(simulator, battle, tmp_path, str(i)) for i, battle in enumerate(battles)]
    script = Path(__file__).with_name("wasm.mjs")
    out = subprocess.run(["node", script, wasm, tmp_path / "tables.json", *files], capture_output=True, text=True)
    assert out.returncode == 0, out.stderr
    *played, calls = map(json.loads, out.stdout.splitlines())
    assert len(played) == len(battles)
    for i, (battle, got) in enumerate(zip(battles, played)):
        raw = simulator.run(battle, digest=True).raw
        digest = json.loads(json.dumps(raw["digest"]))
        assert got == {"digest": digest, "result": raw["result"], "stepped": digest, "forked": digest}, i
    assert calls["acts"] == ["army", None] and calls["over"]
    assert calls["unknown"] == "no action dance"
    assert "level" in calls["empty"] and "building 5" in calls["leftOut"]
    assert calls["fault"] and calls["after"] == calls["fault"]
