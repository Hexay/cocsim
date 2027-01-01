"""The demo site's battles (viewer/src/demo) must be those of the viewer. $COCSIM_WASM names the built engine."""
import json
import subprocess
from pathlib import Path

import pytest
from cocsim import content
from cocsim.viewer import demo
from cocsim.viewer.attack import Attack, autopilot
from cocsim.viewer.game import Game

VIEWER = Path(__file__).parents[1] / "viewer"
HALLS = (3, 9, 18)
LONGEST = 20_000
SHARE = 6       # how much of a shot's way is flown, which JavaScript rounds a little differently


@pytest.fixture(scope="module")
def data(simulator, tmp_path_factory):
    folder = tmp_path_factory.mktemp("data")
    demo.write(simulator, folder)
    return folder


@pytest.fixture(scope="module")
def script(tmp_path_factory):
    """demo.mjs with the demo's TypeScript in it, which not every Node reads."""
    esbuild = VIEWER / "node_modules" / ".bin" / "esbuild"
    if not esbuild.exists():
        pytest.skip("run npm ci in viewer/ first")
    out = tmp_path_factory.mktemp("script") / "demo.mjs"
    subprocess.run([esbuild, Path(__file__).with_name("demo.mjs"), "--bundle", "--platform=node", "--format=esm",
                    "--log-level=warning", "--outfile=%s" % out], check=True)
    return out


def _comparable(frames):
    def cut(shots):
        return [s[:SHARE] + s[SHARE + 1:] for s in shots]
    return [{**f, "recalled": None, "shots": cut(f["shots"]), "flown": [[sub, cut(s)] for sub, s in f["flown"]]} for f in frames]


def test_same_battles_as_the_viewer(simulator, wasm, script, data):
    out = subprocess.run(["node", script, wasm, data, *map(str, HALLS)], capture_output=True, text=True)
    assert out.returncode == 0, out.stderr
    for hall, line in zip(HALLS, out.stdout.splitlines(), strict=True):
        got = json.loads(line)
        with content.using(simulator.version):
            fight = demo.battle(hall)
            game = Game(Attack.on_village(simulator, fight["base"], fight["army"], demo.SEED), autopilot, "")
            game.advance(LONGEST)
        frames, decisions, taps = json.loads(json.dumps([game.frames, game.decisions, game.taps]))
        assert got["taps"] == taps and got["decisions"] == decisions, hall
        for way in ("frames", "again", "forked"):
            assert _comparable(got[way]) == _comparable(frames), (hall, way)


def test_nothing_of_the_builder_is_in_the_data(data):
    menu = json.loads((data / "menu.json").read_text())
    assert not any(menu[k] for k in ("villages", "replays", "ownVillages", "ownArmies"))
