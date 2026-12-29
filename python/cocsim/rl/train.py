"""PPO on the training bases: python -m cocsim.rl.train OUT_FOLDER --minutes 60

Writes `latest.pt` and one line per iteration to `log.jsonl`. The held-out bases are not touched (evaluate.py)."""
import argparse
import json
import time
from collections import deque
from pathlib import Path

import numpy as np
import torch

import cocsim
from cocsim.rl.bases import load
from cocsim.rl.env import AttackEnv
from cocsim.rl.features import TOKENS
from cocsim.rl.fleet import Fleet
from cocsim.rl.policy import Network, PolicyAttacker, batch, logp_entropy, save

GAMMA, LAMBDA = 0.999, 0.95
CLIP, VALUE_WEIGHT, KIND_ENTROPY, PLACE_ENTROPY = 0.2, 0.5, 0.01, 0.003
EPOCHS, MINIBATCH, TARGET_KL, GRAD_NORM = 4, 256, 0.02, 0.5


def advantages(steps, last_value):
    """GAE over one environment's consecutive steps; a cut episode counts as ended with nothing more to win."""
    out, running, after = np.zeros(len(steps), np.float32), 0.0, last_value
    for i in reversed(range(len(steps))):
        s = steps[i]
        if s.done or s.cut:
            running = after = 0.0
        running = s.reward + GAMMA * after - s.choice.value + GAMMA * LAMBDA * running
        out[i], after = running, s.choice.value
    return out


def collect(fleet, attacker, count):
    """At least `count` steps as (steps, advantages), and the results of the episodes that ended."""
    by_env, results, n = {}, [], 0
    for step in fleet.steps(attacker.choose):
        by_env.setdefault(step.env, []).append(step)
        if step.done or step.cut:
            results.append(step.info)
        n += 1
        if n >= count:
            break
    last = attacker.choose([steps[-1].after for steps in by_env.values()])
    steps = [s for rows in by_env.values() for s in rows]
    return steps, np.concatenate([advantages(rows, c.value) for rows, c in zip(by_env.values(), last)]), results


def update(network, optimizer, steps, advantage):
    """PPO epochs over the steps; mean statistics of the last one."""
    device = next(network.parameters()).device
    logp_old = torch.tensor([s.choice.logp for s in steps], device=device)
    advantage = torch.from_numpy(advantage).to(device)
    returns = advantage + torch.tensor([s.choice.value for s in steps], device=device)
    actions = torch.tensor([s.choice.action for s in steps], device=device)
    for epoch in range(EPOCHS):
        stats = []
        for rows in torch.randperm(len(steps)).split(MINIBATCH):
            b, rows = batch([steps[i].view for i in rows], device), rows.to(device)
            slot_of = torch.zeros(TOKENS, dtype=torch.long, device=device)
            slot_of[b["at"]] = torch.arange(len(b["at"]), device=device)
            kinds, wheres, value = network(b)
            logp, kind_h, place_h = logp_entropy(kinds, wheres, actions[rows, 0], slot_of[actions[rows, 1]])
            ratio = (logp - logp_old[rows]).exp()
            a = advantage[rows]
            a = (a - a.mean()) / (a.std() + 1e-6)
            gain = torch.min(ratio * a, ratio.clamp(1 - CLIP, 1 + CLIP) * a).mean()
            miss = (value - returns[rows]).square().mean()
            loss = VALUE_WEIGHT * miss - gain - KIND_ENTROPY * kind_h.mean() - PLACE_ENTROPY * place_h.mean()
            optimizer.zero_grad()
            loss.backward()
            torch.nn.utils.clip_grad_norm_(network.parameters(), GRAD_NORM)
            optimizer.step()
            kl = (ratio - 1 - (logp - logp_old[rows])).mean()
            stats.append([x.item() for x in (kl, miss, kind_h.mean(), place_h.mean())])
        mean = np.mean(stats, axis=0)
        if mean[0] > TARGET_KL:
            break
    spread = returns.var().item()
    return {"kl": mean[0], "explained": 1 - mean[1] / max(spread, 1e-6), "kind_entropy": mean[2], "place_entropy": mean[3],
            "epochs": epoch + 1}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("out", type=Path)
    ap.add_argument("--minutes", type=float, default=60)
    ap.add_argument("--envs", type=int, default=16)
    ap.add_argument("--threads", type=int, default=8)
    ap.add_argument("--steps", type=int, default=2048, help="decisions per iteration")
    ap.add_argument("--lr", type=float, default=3e-4)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--resume", type=Path, help="a checkpoint to go on from")
    ap.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    a = ap.parse_args()
    torch.manual_seed(a.seed)
    a.out.mkdir(parents=True, exist_ok=True)
    simulator, bases = cocsim.Simulator(), load("train")
    envs = [AttackEnv(simulator, bases, augment=True) for _ in range(a.envs)]
    for i, env in enumerate(envs):
        env.reset(seed=1000 * a.seed + i)
    network = PolicyAttacker.load(a.resume).network if a.resume else Network(len(envs[0].vocab))
    network.to(a.device)
    optimizer = torch.optim.AdamW(network.parameters(), a.lr, weight_decay=1e-4, eps=1e-5)
    fleet, attacker = Fleet(envs, lambda env: env.reset()[0], a.threads), PolicyAttacker(network)
    recent, battles, decisions, start = deque(maxlen=200), 0, 0, time.time()
    with open(a.out / "log.jsonl", "a") as log:
        while time.time() - start < 60 * a.minutes:
            clock = time.time()
            steps, advantage, results = collect(fleet, attacker, a.steps)
            collected = time.time()
            stats = update(network, optimizer, steps, advantage)
            battles, decisions = battles + len(results), decisions + len(steps)
            recent.extend(r for r in results if "unsupported" not in r)
            line = {"minutes": (time.time() - start) / 60, "battles": battles, "decisions": decisions,
                    "stars": np.mean([r["stars"] for r in recent] or [0]),
                    "percent": np.mean([r["percent"] for r in recent] or [0]),
                    "collect_s": collected - clock, "update_s": time.time() - collected,
                    "unsupported": sum("unsupported" in r for r in results), **stats}
            log.write(json.dumps({k: round(float(v), 4) for k, v in line.items()}) + "\n")
            log.flush()
            save(network, a.out / "latest.pt", decisions=decisions)


if __name__ == "__main__":
    main()
