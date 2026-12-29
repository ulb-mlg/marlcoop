"""Bounded existential and universal queries over successful trajectories."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from time import monotonic
from typing import Generic, Protocol, TypeVar, cast

from .model import Assignment, Model
from .profiles import Profile

Plan = TypeVar("Plan")


class Encoding(Protocol[Plan]):
    n_agents: int

    def encode(self, model: Model, length: int) -> Callable[[Assignment], Plan]:
        """Constrain exactly this successful length, register events and return a decoder."""
        ...


class BoundedEncoding(Protocol[Plan]):
    n_agents: int

    def encode_bounded(self, model: Model, horizon: int) -> Callable[[Assignment], Plan]:
        """Cover every successful length through horizon and decode without padding."""
        ...


@dataclass(frozen=True)
class Certificate(Generic[Plan]):
    profile: Profile
    horizon: int
    witness: Plan | None
    counterexample: Plan | None
    admits: bool | None
    admits_complement: bool | None

    @property
    def solvable(self) -> bool | None:
        if self.admits or self.admits_complement:
            return True
        if None in (self.admits, self.admits_complement):
            return None
        return False

    @property
    def requires(self) -> bool | None:
        if self.admits is False or self.admits_complement:
            return False
        if self.admits and self.admits_complement is False:
            return True
        return None


class Solver(Generic[Plan]):
    """Reuse the current formula across queries. A timeout applies to each public query."""

    def __init__(self, task: Encoding[Plan] | BoundedEncoding[Plan], horizon: int, *, timeout: float | None = None):
        if type(horizon) is not int or horizon < 0:
            raise ValueError("invalid horizon")
        self.task = task
        self.horizon = horizon
        self.timeout = timeout
        self._cached = None
        self._solutions = {}

    def _deadline(self):
        return None if self.timeout is None else monotonic() + self.timeout

    def _models(self, deadline):
        bounded = getattr(self.task, "encode_bounded", None)
        lengths = (self.horizon,) if bounded else range(getattr(self.task, "lower_bound", 0), self.horizon + 1)
        for length in lengths:
            if deadline is not None and monotonic() >= deadline:
                raise TimeoutError
            if self._cached is None or self._cached[0] != length:
                model = Model(self.task.n_agents)
                encode = bounded or cast(Encoding[Plan], self.task).encode
                decode = encode(model, length)
                self._cached = (length, model, decode)
            yield self._cached[1:]

    @staticmethod
    def _query(model, decode, assumptions, deadline):
        a = model.solve(assumptions, timeout=None if deadline is None else deadline - monotonic())
        if a is None:
            return None
        plan = decode(a)
        if plan is None:
            raise ValueError("a decoded plan cannot be None")
        return plan

    def solve(self, profile: Profile | None = None) -> Plan | None:
        return self._solve(profile, self._deadline())

    def _solve(self, profile: Profile | None, deadline: float | None) -> Plan | None:
        if profile in self._solutions:
            return self._solutions[profile]
        for model, decode in self._models(deadline):
            result = self._query(model, decode, [] if profile is None else [model.profile(profile)], deadline)
            if result is not None:
                self._solutions[profile] = result
                self._solutions.setdefault(None, result)
                return result
        self._solutions[profile] = None
        return None

    def admits(self, profile: Profile) -> bool:
        return self.solve(profile) is not None

    def requires(self, profile: Profile) -> bool:
        deadline = self._deadline()
        return self._solve(None, deadline) is not None and self._solve(~profile, deadline) is None

    def certify(self, profile: Profile) -> Certificate[Plan]:
        deadline = self._deadline()
        plans: list[Plan | None] = [None, None]
        complete = False
        try:
            for model, decode in self._models(deadline):
                flag = model.profile(profile)
                for i, lit in enumerate([flag, -flag]):
                    if plans[i] is None:
                        plans[i] = self._query(model, decode, [lit], deadline)
                if all(p is not None for p in plans):
                    break
            complete = True
        except TimeoutError:
            pass
        positive, negative = [True if p is not None else False if complete else None for p in plans]
        return Certificate(profile, self.horizon, plans[0], plans[1], positive, negative)


def certify(
    task: Encoding[Plan] | BoundedEncoding[Plan], profile: Profile, horizon: int, *, timeout: float | None = None
):
    return Solver(task, horizon, timeout=timeout).certify(profile)
