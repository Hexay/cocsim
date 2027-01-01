"""The viewer's download of the art, with small programs in place of the real one."""
import sys
import time

import pytest

for module in ("numpy", "flatbuffers", "PIL", "texture2ddecoder", "zstandard"):
    pytest.importorskip(module)

from cocsim.art import library  # noqa: E402
from cocsim.art.build import files_of  # noqa: E402
from cocsim.art.fetch import FORMAT, format_of  # noqa: E402
from cocsim.art.files import write_whole  # noqa: E402
from cocsim.viewer import art_download  # noqa: E402
from cocsim.viewer.art_download import ArtDownload  # noqa: E402

STEP = """print('{"doing": "Drawing", "share": 0.5}', flush=True)\n"""


@pytest.fixture
def download(tmp_path, monkeypatch):
    monkeypatch.setattr(art_download, "NEEDS", ())
    return lambda program: ArtDownload(tmp_path / "art", [sys.executable, "-c", program])


def until(download, wanted):
    end = time.monotonic() + 10
    while not wanted(status := download.status()):
        assert time.monotonic() < end, status
        time.sleep(0.01)
    return status


def test_a_download_ends_with_the_art(download, tmp_path):
    folder = str(tmp_path / "art")
    d = download(STEP + "import pathlib; f = pathlib.Path(%r); f.mkdir(); (f / 'index.json').write_text('{}')" % folder)
    assert d.status() == {"type": "absent", "begun": False}
    assert d.change("start")["type"] == "running"
    assert until(d, lambda s: s["type"] != "running") == {"type": "ready"}
    assert d.change("start") == {"type": "ready"}


def test_art_an_older_cocsim_drew_is_updated(download, tmp_path):
    folder = tmp_path / "art"
    folder.mkdir()
    index = folder / "index.json"
    index.write_text('{"parts": []}')
    d = download(STEP + "import pathlib; pathlib.Path(%r).write_text('{\"format\": %d}')" % (str(index), FORMAT))
    assert not d.prepare()
    assert d.status()["type"] == "running"
    assert until(d, lambda s: s["type"] != "running") == {"type": "ready"} and format_of(folder) == FORMAT
    assert not d.prepare()
    assert d.status() == {"type": "ready"}


def test_missing_art_is_downloaded_until_a_person_stops_it(download, monkeypatch):
    d = download(STEP + "import time; time.sleep(60)")
    assert not d.prepare(wanted=False) and d.status()["type"] == "absent"
    with monkeypatch.context() as full:
        full.setattr(art_download, "ROOM", 1 << 62)
        assert not d.prepare()
    assert d.prepare() and d.status()["type"] == "running"
    d.change("stop")
    again = download(STEP)
    assert not again.prepare() and again.status()["type"] == "absent"
    again.change("start")
    until(again, lambda s: s["type"] != "running")
    assert again.prepare()


def test_a_failed_download_says_why_and_can_start_again(download):
    d = download(STEP + "raise SystemExit('no connection')")
    d.change("start")
    assert until(d, lambda s: s["type"] != "running") == {"type": "failed", "error": "no connection"}
    assert d.change("start")["type"] == "running"


def test_a_download_can_be_stopped(download):
    d = download(STEP + "import time; time.sleep(60)")
    d.change("start")
    assert until(d, lambda s: s.get("share")) == {"type": "running", "doing": "Drawing", "share": 0.5}
    process = d.process
    assert d.change("stop") == {"type": "absent", "begun": False}
    assert process.poll() is not None
    assert d.change("stop") == {"type": "absent", "begun": False}


def test_missing_packages_are_noticed(tmp_path, monkeypatch):
    monkeypatch.setattr(art_download, "NEEDS", ("no_such_package",))
    d = ArtDownload(tmp_path / "art", ["never started"])
    assert d.change("start") == {"type": "unavailable"}


def test_a_file_is_replaced_whole(tmp_path):
    write_whole(tmp_path / "a.json", "old")
    write_whole(tmp_path / "a.json", b"new")
    assert [(f.name, f.read_text()) for f in tmp_path.iterdir()] == [("a.json", "new")]


def test_a_lost_connection_is_tried_again(monkeypatch):
    monkeypatch.setattr(library.time, "sleep", lambda seconds: None)
    server, replies = library.Server("fingerprint"), [OSError("lost"), OSError("lost"), b"file"]

    def ask(file, headers):
        reply = replies.pop(0)
        if isinstance(reply, OSError):
            raise reply
        return reply
    monkeypatch.setattr(server, "_ask", ask)
    assert server.get("a") == b"file"
    replies[:] = [OSError("lost")] * library.TRIES
    with pytest.raises(OSError, match="a can't be downloaded: lost"):
        server.get("a")


def test_what_a_builder_needs_is_known_beforehand():
    def sprites(part):
        return {"sprites": [part.use("a.sc", "one"), part.use("b.sc", "two"), part.use(None, "none")]}

    def model(part):
        shape, texture = part.file("c.glb"), part.file("c.sctx")
        return shape[0], texture
    assert files_of(sprites) == {"a.sc", "b.sc"} and files_of(model) == {"c.glb", "c.sctx"}
