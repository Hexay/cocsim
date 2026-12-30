"""Writing files that are there whole or not at all, so that a stopped download can go on where it was."""
from pathlib import Path


def write_whole(path: Path, data: bytes | str):
    new = path.with_name(path.name + ".new")
    new.write_bytes(data.encode() if isinstance(data, str) else data)
    new.replace(path)
