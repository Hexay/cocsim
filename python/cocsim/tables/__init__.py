"""The simulator's own tables, built from the game's CSVs."""
from cocsim.tables.ability_bytes import ability_rows
from cocsim.tables.overlay import build


def build_tables():
    """Of the active content version (src/api.rs `Tables::new`)."""
    return {"overlay": build(), "statics": ability_rows()}
