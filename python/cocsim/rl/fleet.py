"""Many environments on threads, each stepping as soon as its action is known: none waits for the slowest battle."""
from collections import deque, namedtuple
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait

# `after`: the view the step led to, the next episode's first when `done`; `cut`: the episode stopped without a result
Step = namedtuple("Step", "env view choice reward done cut info after")


class Fleet:
    """`begin(env)` starts an episode and returns its first view, or None to retire the environment."""

    def __init__(self, envs, begin, threads):
        self.envs, self.begin = envs, begin
        self.pool = ThreadPoolExecutor(threads)
        self.pending = {self.pool.submit(self._open, i): i for i in range(len(envs))}
        self.ready, self.finished = {}, deque()

    def _open(self, i):
        return None, self.begin(self.envs[i])

    def _advance(self, i, view, choice):
        after, reward, done, cut, info = self.envs[i].step(choice.action)
        if done or cut:
            after = self.begin(self.envs[i])
        return Step(i, view, choice, reward, done, cut, info, after), after

    def steps(self, choose):
        """Yields every finished `Step`; `choose(views)` gives a choice with an `action` for each. Stopping early loses
        nothing: the next call goes on from there."""
        while self.pending or self.ready or self.finished:
            while self.finished:
                yield self.finished.popleft()
            if self.ready:
                waiting, self.ready = self.ready, {}
                for (i, view), choice in zip(waiting.items(), choose(list(waiting.values()))):
                    self.pending[self.pool.submit(self._advance, i, view, choice)] = i
            if not self.pending:
                continue
            finished, _ = wait(self.pending, return_when=FIRST_COMPLETED)
            taken = [(self.pending.pop(f), *f.result()) for f in finished]
            self.ready.update({i: view for i, _, view in taken if view is not None})
            self.finished.extend(step for _, step, _ in taken if step is not None)
