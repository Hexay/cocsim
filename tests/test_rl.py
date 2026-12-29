"""The attack environment, the fleet and the viewer's games, on the example base (the imported bases are not in the repo)."""
import json

import numpy as np
import pytest

gym = pytest.importorskip("gymnasium")

from cocsim import content  # noqa: E402
from cocsim.geometry import MAP, deploy_ring, deployable, footprint  # noqa: E402
from cocsim.rl.army import KINDS, LABELS, WAIT  # noqa: E402
from cocsim.rl.baselines import RandomAttacker, ScriptedAttacker  # noqa: E402
from cocsim.rl.bases import SYMMETRIES, symmetric  # noqa: E402
from cocsim.rl.env import AttackEnv  # noqa: E402
from cocsim.rl.features import SPANS, targets  # noqa: E402
from cocsim.rl.fleet import Fleet  # noqa: E402
from cocsim.viewer.game import Game  # noqa: E402
from cocsim.viewer.learner import LearnerAttack  # noqa: E402

FIXED = {"base": 0, "symmetry": 0, "battle_seed": 5}


@pytest.fixture
def bases(scenario):
    return [{"name": "example", "base": scenario["base"]}]


@pytest.fixture
def env(simulator, bases):
    env = AttackEnv(simulator, bases)
    env.reset(options=FIXED)
    return env


def play(env, attacker):
    total, done = 0.0, False
    while not done:
        _, reward, done, cut, info = env.step(attacker.choose([env.view])[0].action)
        assert not cut
        total += reward
    return total, info


def test_gymnasium_accepts_it(simulator, bases):
    from gymnasium.utils.env_checker import check_env
    env = AttackEnv(simulator, bases)
    view, _ = env.reset(seed=1, options=FIXED)
    assert env.observation_space.contains(view)
    check_env(env, skip_render_check=True)


@pytest.mark.parametrize("attacker", [RandomAttacker(3), ScriptedAttacker()], ids=["random", "scripted"])
def test_legal_actions_are_never_refused(simulator, env, attacker):
    total, info = play(env, attacker)
    assert info["refused"] == 0
    assert total == pytest.approx(info["stars"] + info["percent"] / 100)
    again = simulator.run(env.session.replay())
    assert (again.stars, again.percent, again.ended_by) == (info["stars"], info["percent"], info["ended_by"])


@pytest.mark.parametrize("k", range(SYMMETRIES))
def test_symmetries_keep_the_base_whole(simulator, scenario, k):
    base = scenario["base"]
    with content.using(simulator.version):
        moved = symmetric(base, k)

        def tiles(b):
            out = set()
            for r in b["buildings"]:
                w, h = footprint("buildings", r["name"])
                assert 0 <= r["x"] <= MAP - w and 0 <= r["y"] <= MAP - h
                out |= {(r["x"] + i, r["y"] + j) for i in range(w) for j in range(h)}
            return out
        assert len(tiles(moved)) == len(tiles(base))
        assert deployable(moved).sum() == deployable(base).sum()
        assert all(deploy_ring(deployable(moved), 48))


def test_the_view_hides_what_an_attacker_cannot_see(simulator, env):
    tesla = env.vocab[content_id(simulator, "Hidden Tesla")]
    assert tesla not in env.view["types"][env.view["mask"]]
    assert env.view["kinds"][WAIT] == 0 and not env.view["mask"][SPANS["units"]][2:].any()


def content_id(simulator, name):
    with content.using(simulator.version):
        return content.ids("buildings")[name]


def test_fleet_loses_no_step(simulator, bases):
    fleet = Fleet([AttackEnv(simulator, bases) for _ in range(3)], lambda e: e.reset(options=FIXED)[0], 3)
    by_env, count = {}, 0
    while count < 60:
        for step in fleet.steps(RandomAttacker(1).choose):
            by_env.setdefault(step.env, []).append(step)
            count += 1
            if count % 7 == 0:      # stop in the middle, again and again
                break
    for steps in by_env.values():
        for a, b in zip(steps, steps[1:]):
            assert a.after is b.view


def chosen(game):
    return [(d["sub"], d["kind"], d["where"]) for d in game.decisions]


def test_a_watched_battle_is_the_battle(simulator, env):
    game = Game(LearnerAttack(env), ScriptedAttacker(), "example")
    for until in range(150, 20_000, 700):
        game.advance(until)
    last = game.frames[-1]
    assert last["over"] and [f["sub"] for f in game.frames] == sorted({f["sub"] for f in game.frames})
    again = simulator.run(json.loads(game.replay()), digest=True)
    assert (again.stars, again.percent) == (last["stars"], last["percent"])
    assert again.raw["digest"][-1][0] == last["sub"]


def test_a_fork_keeps_the_past_and_the_original(simulator, env):
    game = Game(LearnerAttack(env), ScriptedAttacker(), "example")
    game.advance(2000)
    same, person = (game.fork(1500, mind, "fork") for mind in (game.mind, None))
    before = [f for f in game.frames if f["sub"] <= person.frames[-1]["sub"]]
    assert person.frames == before and 1400 < person.frames[-1]["sub"] <= 1500
    person.advance(2000)
    assert person.frames[-1]["sub"] >= 2000 and len(person.decisions) < len(game.decisions)
    same.advance(2000)
    assert chosen(same) == chosen(game) and same.frames == game.frames


def test_a_person_taps(simulator, env):
    game = Game(LearnerAttack(env), None, "example")
    dragon = LABELS.index("Dragon")
    assert game.tap(dragon, 25 * 512, 25 * 512) == "tile" and not game.taps
    x, y = env.encoder.spots[SPANS["ring"].start].tolist()
    assert game.tap(dragon, x, y) is None
    game.advance(300)
    assert game.frames[-1]["left"][dragon] == KINDS[dragon][4] - 1 and len(game.taps) == 1


def test_policy_actions_and_checkpoint(env, tmp_path):
    torch = pytest.importorskip("torch")
    from cocsim.rl.policy import Network, PolicyAttacker, batch, logp_entropy, save
    torch.manual_seed(0)
    network = Network(len(env.vocab), width=32, layers=1, heads=2)
    attacker = PolicyAttacker(network)
    views = [env.view]
    for _ in range(12):
        choice, = attacker.choose([env.view])
        kind, token = choice.action
        assert env.view["kinds"][kind] and (not targets(kind) or env.view["mask"][token])
        b = batch([env.view])
        slot = (b["at"] == token).nonzero()[:, 0] if targets(kind) else torch.zeros(1, dtype=torch.long)
        logp = logp_entropy(*network(b)[:2], torch.tensor([kind]), slot)[0]
        assert logp.item() == pytest.approx(choice.logp, abs=1e-4)
        env.step(choice.action)
        views.append(env.view)
    thought = attacker.explain(env.view)
    assert sum(thought["kinds"]) == pytest.approx(1, abs=1e-4)
    save(network, tmp_path / "p.pt")
    twin = PolicyAttacker.load(tmp_path / "p.pt").network
    # trimming unused slots must not change what the network says
    alone, together = network(batch(views[:1])), twin(batch(views))
    assert np.allclose(alone[0][0].detach(), together[0][0].detach(), atol=1e-4)
    assert alone[2][0].item() == pytest.approx(together[2][0].item(), abs=1e-4)
