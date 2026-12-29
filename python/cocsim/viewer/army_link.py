"""The game's own army links: https://link.clashofclans.com/en?action=CopyArmy&army=...

The army is sections of a letter and "-" separated entries. u: troops and siege machines, s: spells, i and d: the same from
the Clan Castle, each "COUNTxID"; h: heroes, "ID[mMODE][pPET][eITEM[_ITEM]]". Ids count from the first of their table."""
import re
from urllib.parse import parse_qs, urlsplit

from cocsim import content
from cocsim.viewer.armies import _is_siege

HOST = "link.clashofclans.com"
START = "https://%s/en?action=CopyArmy&army=" % HOST
ENTRY = r"\d+x\d+"
HERO = r"(\d+)(?:m\d+)?(?:p(\d+))?(?:e(\d+)(?:_(\d+))?)?"
SECTION = re.compile(r"h(?P<heroes>[\dmpe_-]+)|(?P<key>[usid])(?P<entries>%s(?:-%s)*)" % (ENTRY, ENTRY))
FIRST = {"characters": 4_000_000, "spells": 26_000_000, "heroes": 28_000_000, "pets": 73_000_000, "character_items": 90_000_000}


def _name(table: str, index: str) -> str:
    name = content.names(table).get(FIRST[table] + int(index))
    if name is None:
        raise ValueError("this army link has something this game version doesn't know")
    return name


def _hero(entry: str) -> dict:
    found = re.fullmatch(HERO, entry)
    if not found:
        raise ValueError("not an army link")
    hero, pet, *items = found.groups()
    return {"name": _name("heroes", hero), "pet": _name("pets", pet) if pet else None,
            "equipment": [_name("character_items", i) for i in items if i]}


def read(link: str) -> dict:
    """The choice (armies.py) an army link stands for."""
    url = urlsplit(link.strip())
    code = "".join(parse_qs(url.query).get("army", []))
    if url.hostname != HOST or not code or SECTION.sub("", code):
        raise ValueError("not an army link")
    choice = {"units": {}, "sieges": {}, "spells": {}, "heroes": [], "castle": {"units": {}, "sieges": {}, "spells": {}}}
    for section in SECTION.finditer(code):
        if section["heroes"]:
            choice["heroes"] = [_hero(e) for e in section["heroes"].split("-")]
            continue
        into = choice["castle"] if section["key"] in "id" else choice
        for count, index in (e.split("x") for e in section["entries"].split("-")):
            name = _name("spells" if section["key"] in "sd" else "characters", index)
            into["spells" if section["key"] in "sd" else "sieges" if _is_siege(name) else "units"][name] = int(count)
    return choice


def write(choice: dict) -> str:
    def entries(letter, table, *counts):
        rows = ["%dx%d" % (c, content.ids(table)[n] - FIRST[table]) for part in counts for n, c in part.items() if c]
        return letter + "-".join(rows) if rows else ""

    def number(table, name):
        return str(content.ids(table)[name] - FIRST[table])
    heroes = [number("heroes", h["name"]) + ("p" + number("pets", h["pet"]) if h["pet"] else "")
              + ("e" + "_".join(number("character_items", i) for i in h["equipment"]) if h["equipment"] else "")
              for h in choice["heroes"]]
    castle = choice["castle"]
    return START + ("h" + "-".join(heroes) if heroes else "") + entries("i", "characters", castle["units"], castle["sieges"]) \
        + entries("d", "spells", castle["spells"]) + entries("u", "characters", choice["units"], choice["sieges"]) \
        + entries("s", "spells", choice["spells"])
