"""The game's CSV tables as {entity name: [level row, ...]}.

Row 1 holds the column names, row 2 their types. A row with a Name starts an entity, rows without one are its next levels,
and a blank cell takes the previous level's value.
"""
import csv
from pathlib import Path

Level = dict[str, object]
Table = dict[str, list[Level]]

# columns whose blank cells stay blank
RAW_COLUMNS = {"buildings": {"Weapon"}}


def _parse(value: str, kind: str) -> object:
    if value == "":
        return None
    if kind == "int":
        try:
            return int(value)
        except ValueError:
            return value  # a few int columns hold expressions or lists
    if kind == "boolean":
        return value.upper() == "TRUE"
    return value


def load_table(path: Path) -> Table:
    with open(path, newline="", encoding="utf-8") as f:
        rows = list(csv.reader(f))
    columns, kinds = rows[0], rows[1]
    if columns[0] != "Name":
        raise ValueError(f"{path.name}: unsupported layout (first column {columns[0]!r})")
    own = RAW_COLUMNS.get(path.stem, ())
    table: Table = {}
    group: list[Level] = []
    for row in rows[2:]:
        if not any(row):
            continue
        parsed = {col: _parse(val, kind) for col, kind, val in zip(columns, kinds, row)}
        if parsed["Name"] is not None:
            group = [parsed]
            table[parsed["Name"]] = group
            continue
        if not group:
            raise ValueError(f"{path.name}: continuation row before any named entity")
        group.append({**group[-1], **{k: v for k, v in parsed.items() if v is not None or k in own}})
    return table
