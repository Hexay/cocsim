"""Reads FlatBuffers tables by field number, without generated code."""
import struct
from collections.abc import Iterator


class Table:
    def __init__(self, data: bytes, at: int):
        self.data, self.at = data, at
        self.fields = at - struct.unpack_from("<i", data, at)[0]
        self.size = struct.unpack_from("<H", data, self.fields)[0]

    def _find(self, field: int) -> int | None:
        entry = 4 + 2 * field
        offset = struct.unpack_from("<H", self.data, self.fields + entry)[0] if entry < self.size else 0
        return self.at + offset if offset else None

    def _follow(self, field: int) -> int | None:
        at = self._find(field)
        return None if at is None else at + struct.unpack_from("<I", self.data, at)[0]

    def number(self, field: int, kind: str = "I", default: int | None = 0):
        at = self._find(field)
        return default if at is None else struct.unpack_from("<" + kind, self.data, at)[0]

    def table(self, field: int) -> "Table | None":
        at = self._follow(field)
        return None if at is None else Table(self.data, at)

    def text(self, field: int) -> str:
        at = self._follow(field)
        return "" if at is None else _text(self.data, at)

    def structs(self, field: int, kind: str) -> list[tuple]:
        """A vector of structs (or of one number: 1-tuples) laid out as `kind`."""
        at = self._follow(field)
        if at is None:
            return []
        step = struct.calcsize("<" + kind)
        count = struct.unpack_from("<I", self.data, at)[0]
        return list(struct.iter_unpack("<" + kind, self.data[at + 4:at + 4 + count * step]))

    def raw(self, field: int, width: int = 1) -> bytes:
        at = self._follow(field)
        if at is None:
            return b""
        return self.data[at + 4:at + 4 + width * struct.unpack_from("<I", self.data, at)[0]]

    def _targets(self, field: int) -> Iterator[int]:
        at = self._follow(field)
        if at is not None:
            for i in range(struct.unpack_from("<I", self.data, at)[0]):
                entry = at + 4 + 4 * i
                yield entry + struct.unpack_from("<I", self.data, entry)[0]

    def tables(self, field: int) -> list["Table"]:
        return [Table(self.data, at) for at in self._targets(field)]

    def texts(self, field: int) -> list[str]:
        return [_text(self.data, at) for at in self._targets(field)]


def _text(data: bytes, at: int) -> str:
    return data[at + 4:at + 4 + struct.unpack_from("<I", data, at)[0]].decode()


def root(data: bytes) -> Table:
    return Table(data, struct.unpack_from("<I", data)[0])


def sized(data: bytes, at: int) -> tuple[Table, int]:
    """The table of a buffer that follows its own length, and where the next thing starts."""
    size = struct.unpack_from("<I", data, at)[0]
    return root(data[at + 4:at + 4 + size]), at + 4 + size
