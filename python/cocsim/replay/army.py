"""What the attacker brings: with nothing left to deploy or fight, the battle ends."""


def army(doc):
    """{"units", "spells", "sieges": [[id, count]], "cc": [[id, level index, count]], "heroes": [id]}. A hero is there
    when the line-up names it and it is not being upgraded (state 0 or 1)."""
    a = doc["attacker"]
    state = {h["id"]: h["cnt"] for h in a.get("hero_states") or []}

    def units(key):
        return [[u["id"], u["cnt"]] for u in a.get(key) or [] if u["cnt"] > 0]
    return {"units": units("units"), "spells": units("spells"), "sieges": units("sieges"),
            "cc": [[u["id"], u["lvl"], u["cnt"]] for u in a.get("alliance_units") or [] if u["cnt"] > 0],
            "heroes": [h for h in a.get("home_village_hero_line_up") or [] if state.get(h, 0) > 1]}
