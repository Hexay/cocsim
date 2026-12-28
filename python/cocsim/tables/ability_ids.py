"""Ability list columns: names and their 1-based levels, both `;`-separated."""


def split_list(value):
    return [s for s in str(value if value is not None else "").split(";") if s]


def ability_pairs(level, names_column, levels_column, ids):
    """[(ability id, level index)] of one level row. `ids`: ability name -> id."""
    return [(ids[n], int(lv) - 1) for n, lv in zip(split_list(level.get(names_column)), split_list(level.get(levels_column)))
            if n in ids]
