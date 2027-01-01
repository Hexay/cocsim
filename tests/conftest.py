import json
import os
from pathlib import Path

import cocsim
import pytest
from cocsim import content

EXAMPLE = Path(__file__).parents[1] / "examples" / "dragons.json"


@pytest.fixture(scope="session")
def simulator():
    if not (content.folder(cocsim.DEFAULT_VERSION) / "logic").is_dir():
        pytest.skip("no game tables; run: cocsim fetch")
    return cocsim.Simulator()


@pytest.fixture(scope="session")
def wasm():
    path = os.environ.get("COCSIM_WASM")
    if not path:
        pytest.skip("no $COCSIM_WASM; see docs/wasm.md")
    return Path(path).resolve()


@pytest.fixture
def scenario():
    return json.loads(EXAMPLE.read_text())
