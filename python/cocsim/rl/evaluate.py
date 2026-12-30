"""Scores attackers on the held-out bases: python -m cocsim.rl.evaluate random scripted CHECKPOINT.pt"""
import argparse
import json
from collections import deque

import numpy as np

import cocsim
from cocsim.rl.baselines import RandomAttacker, ScriptedAttacker
from cocsim.rl.bases import load
from cocsim.rl.env import AttackEnv
from cocsim.rl.fleet import Fleet

RESAMPLES = 2000


def attack(simulator, bases, attacker, seeds=2, threads=8):
    """The result of an attack on every base with every battle seed."""
    jobs = deque((b, s) for b in range(len(bases)) for s in range(seeds))

    def begin(env):
        try:
            base, seed = jobs.popleft()
        except IndexError:
            return None
        return env.reset(options={"base": base, "battle_seed": 1000 + seed})[0]
    # two battles a thread keep it busy; each holds its own copy of the game's tables
    fleet = Fleet([AttackEnv(simulator, bases) for _ in range(min(2 * threads, len(jobs)))], begin, threads)
    return [step.info for step in fleet.steps(attacker.choose) if step.done or step.cut]


def summarize(results, seed=0):
    """Means with 95% intervals from resampling bases, not battles: battles on one base are not independent."""
    played = [r for r in results if "unsupported" not in r]
    by_base = {}
    for r in played:
        by_base.setdefault(r["base"], []).append((r["stars"], r["percent"], r["stars"] == 3))
    means = np.array([np.mean(v, axis=0) for v in by_base.values()])
    draws = np.random.default_rng(seed).integers(len(means), size=(RESAMPLES, len(means)))
    low, high = np.percentile(means[draws].mean(1), [2.5, 97.5], axis=0)
    out = {name: [round(float(v), 3) for v in (mean, lo, hi)]
           for name, mean, lo, hi in zip(("stars", "percent", "three_star"), means.mean(0), low, high)}
    return {**out, "bases": len(means), "battles": len(played), "unsupported": len(results) - len(played),
            "refused": sum(r["refused"] for r in played)}


def attacker_named(name, simulator):
    if name == "random":
        return RandomAttacker()
    if name == "scripted":
        return ScriptedAttacker()
    from cocsim.rl.policy import PolicyAttacker
    return PolicyAttacker.load(name)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("attackers", nargs="+")
    ap.add_argument("--split", default="test", choices=("train", "test"))
    ap.add_argument("--seeds", type=int, default=2, help="battles per base")
    ap.add_argument("--threads", type=int, default=8)
    a = ap.parse_args()
    simulator, bases = cocsim.Simulator(), load(a.split)
    for name in a.attackers:
        results = attack(simulator, bases, attacker_named(name, simulator), a.seeds, a.threads)
        print(name, json.dumps(summarize(results)), flush=True)


if __name__ == "__main__":
    main()
