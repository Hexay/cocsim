"""The art readers, on made-up data: the game's own files are never part of the tests."""
import json
from types import SimpleNamespace

import pytest

np = pytest.importorskip("numpy")
flatbuffers = pytest.importorskip("flatbuffers")
for module in ("PIL", "texture2ddecoder", "zstandard"):
    pytest.importorskip(module)

from cocsim import content  # noqa: E402
from cocsim.art import catalogue, effects, sounds  # noqa: E402
from cocsim.art.flat import root  # noqa: E402
from cocsim.art.halves import save_halves  # noqa: E402
from cocsim.art.models import _matrices, _track  # noqa: E402
from cocsim.art.parts import Part, Rows, _drawn  # noqa: E402
from cocsim.art.states import role, states  # noqa: E402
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


def test_sprites_have_as_many_directions_as_the_tables_say():
    part = SimpleNamespace(use=lambda file, export: export)
    row = {"SWF": "a.sc", "ExportName": "ram", "HasDirections": "TRUE"}
    moves = {"walk": {**row, "DirectionCount": "9"}, "idle": row, "die": {**row, "HasDirections": "FALSE"}}
    clips = catalogue._clips(moves, part)
    assert {action: len(c["clips"]) for action, c in clips.items()} == {"walk": 9, "idle": 3, "die": 1}
    assert catalogue._shot("trollBoulder_lvl1", part)["views"] == ["trollBoulder_lvl1_%d" % i for i in (1, 2, 3)]


def test_walls_have_corners_from_level_9(simulator):
    names = {}

    def use(file, export):
        return None if export and "lvl8_corner" in export else names.setdefault(export, len(names))
    part = SimpleNamespace(use=use, clips={})
    with content.using(simulator.version):
        walls = [catalogue._building("Wall", level, False, {}, part) for level in (8, 9, 17)]
    assert [w["corners"] for w in walls] == [[], ["end", "turn"], ["end", "turn", "tee"]]
    assert [len(w["sprites"]) for w in walls] == [8, 8, 8]


def test_large_images_have_a_copy_at_half_the_size(tmp_path):
    pixels = np.zeros((1001, 1000, 4), np.uint8)
    pixels[:2, :2] = [[[200, 0, 0, 255], [0, 0, 0, 0]], [[0, 0, 0, 0], [0, 100, 0, 101]]]
    Image.fromarray(pixels).save(tmp_path / "large.png")
    Image.fromarray(pixels[:9, :9]).save(tmp_path / "small.png")
    assert save_halves(tmp_path, ["large", "small"]) == ["large"]
    half = np.array(Image.open(tmp_path / "large.half.png"))
    assert half.shape == (501, 500, 4) and half[0, 0].tolist() == [50, 25, 0, 89]
    made = (tmp_path / "large.half.png").stat().st_mtime_ns
    assert save_halves(tmp_path, ["large"]) == ["large"] and (tmp_path / "large.half.png").stat().st_mtime_ns == made


def test_tracks_hold_and_resume():
    words = np.array([2, 10, 11, 20, 21, -3, 1, 30, 31], np.int16)
    assert _track(words, 2, 6).tolist() == [[10, 11], [20, 21], [20, 21], [20, 21], [20, 21], [30, 31]]
    with pytest.raises(ValueError):
        _track(words, 2, 7)


def test_matrices_turn_then_move():
    half = np.sqrt(0.5)
    m = _matrices(np.array([[0, half, 0, half]]), np.array([[5, 0, 0]]), np.array([[2, 2, 2]]))[0]
    assert np.allclose(m @ [0, 0, 1, 1], [7, 0, 0, 1])      # a quarter turn about y takes z to x


def test_rows_keep_images_apart():
    rng = np.random.default_rng(0)
    sizes = {i: tuple(int(n) for n in rng.integers(20, 300, 2)) for i in range(120)}
    rows = Rows(sizes)
    used = np.zeros((rows.height, rows.width), bool)
    for key, (x, y) in rows.at.items():
        w, h = sizes[key]
        spot = used[y:y + h, x:x + w]
        assert spot.shape == (h, w) and not spot.any()
        spot[:] = True


def test_a_stencil_is_not_drawn():
    kinds = [None, 38, None, 39, None, 40, None]        # start of the mask, what it cuts, its end
    assert [piece[0] for piece in _drawn([(i, -1, -1) for i in range(7)], kinds)] == [0, 4, 6]


def test_a_part_holds_the_pixels_its_shapes_use(tmp_path):
    texture = np.random.default_rng(0).integers(0, 255, (64, 64, 4), np.uint8)
    corners = [(0, 0, 10 / 64, 20 / 64), (5, 0, 15 / 64, 20 / 64), (0, 5, 10 / 64, 25 / 64)]
    clip = SimpleNamespace(rate=24, children=[1, 2], names=["", "bounds"], labels=[""], blends=[0, 0], bank=0,
                           frames=[[(0, 0, 0xFFFF), (1, 0xFFFF, 0xFFFF)]])
    file = SimpleNamespace(exports={"cannon": 9}, shapes={1: [(0, corners)], 2: [(0, corners)]}, clips={9: clip},
                           banks={0: SimpleNamespace(matrices=[(1, 0, 0, 1, 3, 4)], colors=[])}, masks={})
    part = Part(SimpleNamespace(sprites=lambda name: file, image=lambda name, number: texture))
    assert part.use("a.sc", "nothing") is None and part.use(None, "cannon") is None
    cannon = part.use("a.sc", "cannon")
    part.save(tmp_path / "x" / "Cannon-1", {"sprites": [cannon]})
    saved = json.loads((tmp_path / "x" / "Cannon-1.json").read_text())
    image = np.array(Image.open(tmp_path / "x" / "Cannon-1.png"))
    assert list(image.shape[:2]) == saved["size"][::-1]
    clip = saved["clips"][str(cannon)]
    assert clip["frames"] == [[0, 0, -1]] and saved["matrices"] == [[1, 0, 0, 1, 3, 4]]
    x, y, u, v = saved["shapes"][str(clip["children"][0])][0][:4]
    assert (x, y) == (0, 0) and image[int(v), int(u)].tolist() == texture[20, 10].tolist()


def test_what_named_clips_mean():
    assert [role("turret", 360), role("turret", 1), role("d2", 20), role("resource", 100)] == ["aim", None, "fire", "full"]
    tower = ["idle_start", "", "", "idle_end", "load_start", "", "load_end", "attack_start", "", "attack_end"]
    assert states(tower) == {"asleep": [0, 3], "fire": [7, 9]}
    reloads = ["idle", "attack_start", "", "attack_end", "load_start", "", "load_end"]
    assert states(reloads) == {"asleep": [0, 1], "fire": [1, 6]}
    hall = ["deactive_start", "deactive_idle", "", "active_start", "active_idle", "", "active_end"]
    assert states(hall) == {"asleep": [1, 3], "awake": [4, 6]} and states(["", "38", ""]) == {}


def test_a_part_keeps_a_models_colors(tmp_path):
    part = Part(sources=None)
    skin = np.zeros((8, 8, 4), np.uint8)
    skin[2, 5] = 200, 100, 50, 0
    model = SimpleNamespace(points=np.array([[0, 3.0, 4.0]]), uvs=np.array([[5.5 / 8, 2.5 / 8]]), joints=np.zeros((1, 4), int),
                            weights=np.array([[1.0, 0, 0, 0]]), corners=np.zeros((1, 3), int))
    bones = np.tile(np.eye(4)[:3] * 2, (2, 1, 1, 1))
    part.set_model(model, {"idle": {"rate": 30.0, "start": 0, "scale": 1.0, "bones": bones}}, skin)
    part.save(tmp_path / "king", {})
    king, data = json.loads((tmp_path / "king.json").read_text())["model"], (tmp_path / "king.model").read_bytes()
    x, y, z, u, v = np.frombuffer(data, "<f4", 5)
    assert (x, y, z) == (0, 3, 4) and np.frombuffer(data, "<u2", 4, 24).tolist() == [65535, 0, 0, 0]
    assert np.array(Image.open(tmp_path / "king.png"))[int(v), int(u)].tolist() == [200, 100, 50, 255]
    assert king["motions"]["idle"] == {"rate": 30.0, "start": 0, "scale": 1.0, "first": 0, "count": 2}
    assert [king[k] for k in ("vertices", "bones", "corners", "reach")] == [1, 1, 3, 13.0]      # twice as far, and 1.3 to be sure
    assert np.frombuffer(data, "<f4", 24, 32).tolist() == bones.ravel().tolist() and len(data) == 32 + 2 * 48 + 3 * 2


def test_every_named_sound_belongs_to_something(simulator):
    with content.using(simulator.version):
        units = {n for t in ("characters", "heroes", "pets") for n in content.table(t)}
        assert set(sounds.UNITS) <= units
        assert set(sounds.SPELLS) == set(effects.SPELLS) <= set(content.table("spells"))
        assert set(sounds.SHOTS) <= set(content.table("buildings"))
