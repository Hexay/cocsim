"""The art readers, on made-up data: the game's own files are never part of the tests."""
import json
from types import SimpleNamespace

import pytest

np = pytest.importorskip("numpy")
flatbuffers = pytest.importorskip("flatbuffers")
for module in ("PIL", "texture2ddecoder", "zstandard"):
    pytest.importorskip(module)

from cocsim.art.flat import root  # noqa: E402
from cocsim.art.models import _matrices, _track  # noqa: E402
from cocsim.art.pack import PAGE, Pack, Pages  # noqa: E402
from PIL import Image  # noqa: E402


def test_flat_tables_read_back():
    b = flatbuffers.Builder(0)
    name = b.CreateString("cannon")
    numbers = b.CreateNumpyVector(np.array([3, 1, 2], np.uint16))
    b.StartObject(4)
    b.PrependUOffsetTRelativeSlot(0, name, 0)
    b.PrependUOffsetTRelativeSlot(1, numbers, 0)
    b.PrependUint32Slot(2, 70, 0)
    b.Finish(b.EndObject())
    table = root(bytes(b.Output()))
    assert table.text(0) == "cannon"
    assert table.structs(1, "H") == [(3,), (1,), (2,)]
    assert table.number(2) == 70
    assert table.number(3, default=None) is None and table.text(9) == ""


def test_tracks_hold_and_resume():
    words = np.array([2, 10, 11, 20, 21, -3, 1, 30, 31], np.int16)
    assert _track(words, 2, 6).tolist() == [[10, 11], [20, 21], [20, 21], [20, 21], [20, 21], [30, 31]]
    with pytest.raises(ValueError):
        _track(words, 2, 7)


def test_matrices_turn_then_move():
    half = np.sqrt(0.5)
    m = _matrices(np.array([[0, half, 0, half]]), np.array([[5, 0, 0]]), np.array([[2, 2, 2]]))[0]
    assert np.allclose(m @ [0, 0, 1, 1], [7, 0, 0, 1])      # a quarter turn about y takes z to x


def test_pages_keep_images_apart():
    rng = np.random.default_rng(0)
    sizes = {i: tuple(int(n) for n in rng.integers(20, 900, 2)) for i in range(120)}
    pages = Pages(sizes)
    used = [np.zeros((h, PAGE), bool) for h in pages.heights]
    for key, (page, x, y) in pages.at.items():
        w, h = sizes[key]
        spot = used[page][y:y + h, x:x + w]
        assert spot.shape == (h, w) and not spot.any()
        spot[:] = True


def test_pack_keeps_a_models_colors(tmp_path):
    pack = Pack(library=None)
    skin = np.zeros((8, 8, 4), np.uint8)
    skin[2, 5] = 200, 100, 50, 0
    model = SimpleNamespace(points=np.zeros((1, 3)), uvs=np.array([[5.5 / 8, 2.5 / 8]]), joints=np.zeros((1, 4), int),
                            weights=np.array([[1.0, 0, 0, 0]]), corners=np.zeros((1, 3), int))
    pack.add_model("king", model, {"idle": {"rate": 30.0, "start": 0, "bones": np.zeros((2, 1, 3, 4))}}, skin)
    pack.save(tmp_path, {})
    art = json.loads((tmp_path / "art.json").read_text())
    king = art["models"]["king"]
    page = np.array(Image.open(tmp_path / art["pages"][king["page"]]))
    u, v = king["uvs"]
    assert page[int(v * page.shape[0]), int(u * PAGE)].tolist() == [200, 100, 50, 255]
    assert [len(f) for f in king["motions"]["idle"]["frames"]] == [12, 12]
