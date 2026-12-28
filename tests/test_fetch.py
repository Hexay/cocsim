import hashlib
import json
import lzma

import pytest
from cocsim import download
from cocsim.download import decode, fetch

CSV = b'"Name","Hitpoints"\n"String","int"\n"Wall",100\n'


def published(text):
    packed = lzma.compress(text, format=lzma.FORMAT_ALONE)
    return packed[:5] + len(text).to_bytes(4, "little") + packed[13:]


def test_decode():
    assert decode(CSV) == CSV
    assert decode(published(CSV)) == CSV
    assert decode(b"Sig:" + bytes(64) + published(CSV)) == CSV


@pytest.fixture
def server(tmp_path, monkeypatch):
    files = {"logic/walls.csv": published(CSV), "globals.json": b"{}", "sc/art.sc": b"art"}
    manifest = {"version": "1.2.3", "files": [{"file": n, "sha": hashlib.sha1(b).hexdigest()} for n, b in files.items()]}
    files["fingerprint.json"] = json.dumps(manifest).encode()
    monkeypatch.setenv("COCSIM_HOME", str(tmp_path / "home"))
    monkeypatch.setattr(download, "_get", lambda _fingerprint, name: files[name])
    return files


def test_fetch(server):
    out = fetch("1.2.3", "f" * 40)
    assert (out / "logic" / "walls.csv").read_bytes() == CSV
    assert sorted(p.name for p in out.iterdir()) == ["globals.json", "logic"]


def test_a_damaged_file_leaves_nothing_behind(server):
    server["globals.json"] = b"{ }"
    with pytest.raises(ValueError, match="checksum"):
        fetch("1.2.3", "f" * 40)
    with pytest.raises(ValueError, match="is content 1.2.3"):
        fetch("1.2.4", "f" * 40)
