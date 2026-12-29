"""Speed and memory of one battle: python examples/benchmark.py [BATTLE.json] [--threads 1 4 8] [--seconds 5]"""
import argparse
import json
import resource
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import cocsim

STEP_S = 0.016


def memory_mb():
    return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024     # Linux counts in KiB


def rate(sim, battle, threads, seconds):
    """(battles per second, CPU seconds per battle) over about `seconds`."""
    def work(until):
        done = 0
        while time.perf_counter() < until:
            sim.run(battle)
            done += 1
        return done
    wall, cpu = time.perf_counter(), time.process_time()
    with ThreadPoolExecutor(threads) as pool:
        done = sum(pool.map(work, [wall + seconds] * threads))
    return done / (time.perf_counter() - wall), (time.process_time() - cpu) / done


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("battle", nargs="?", default=Path(__file__).with_name("dragons.json"))
    ap.add_argument("--threads", type=int, nargs="+", default=[1, 4, 8])
    ap.add_argument("--seconds", type=float, default=5)
    a = ap.parse_args()
    battle = json.loads(Path(a.battle).read_text())

    start = time.perf_counter()
    sim = cocsim.Simulator()
    print("load tables   %.2f s, %.0f MB" % (time.perf_counter() - start, memory_mb()))
    length = sim.run(battle).seconds
    print("battle        %.1f s, %d steps" % (length, round(length / STEP_S)))
    for threads in a.threads:
        battles, cpu = rate(sim, battle, threads, a.seconds)
        print("%2d threads    %6.1f battles/s, %9s steps/s, %5.1f ms CPU per battle, %.0f MB peak" % (
            threads, battles, format(round(battles * length / STEP_S), ","), cpu * 1000, memory_mb()))


if __name__ == "__main__":
    main()
