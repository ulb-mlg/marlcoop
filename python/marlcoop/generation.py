"""Shared proposal filtering. The sampler owns the distribution of candidate tasks."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from random import Random
from typing import TypeVar

from .profiles import Asymmetric, Convergent, Divergent, Interdependent, Profile, Sequential
from .solver import BoundedEncoding, Encoding, Solver


class Predicate:
    """Boolean predicate on a task. Subexpressions may refer to different trajectories."""

    def holds(self, solver: Solver[object]) -> bool:
        raise NotImplementedError

    def __and__(self, other: Predicate):
        return _Combined("and", self, other)

    def __or__(self, other: Predicate):
        return _Combined("or", self, other)

    def __invert__(self):
        return _Combined("not", self, None)


@dataclass(frozen=True)
class _Combined(Predicate):
    op: str
    left: Predicate
    right: Predicate | None

    def holds(self, solver):
        value = self.left.holds(solver)
        if self.right is None:
            return not value
        if self.op == "and":
            return value and self.right.holds(solver)
        return value or self.right.holds(solver)


@dataclass(frozen=True)
class Requires(Predicate):
    profile: Profile

    def holds(self, solver):
        return solver.requires(self.profile)


@dataclass(frozen=True)
class Admits(Predicate):
    profile: Profile

    def holds(self, solver):
        return solver.admits(self.profile)


@dataclass(frozen=True)
class Solvable(Predicate):
    def holds(self, solver):
        return solver.solve() is not None


def canonical(target: Profile) -> Predicate:
    """Canonical among the five thesis profiles. Non-required profiles remain admissible."""
    profiles = (Asymmetric(), Sequential(2), Divergent(2), Convergent(2), Interdependent(2))
    if target not in profiles:
        raise ValueError("canonical supports the five thesis profiles")
    rule = Requires(target)
    for p in profiles:
        if p != target and not (target == Interdependent(2) and p == Sequential(2)):
            rule = rule & ~Requires(p)
    return rule


class PoolExhausted(RuntimeError):
    """The proposal budget ended before enough tasks were certified."""

    def __init__(self, accepted: int, attempts: int, unknown: int):
        self.accepted = accepted
        self.attempts = attempts
        self.unknown = unknown
        super().__init__(f"accepted {accepted} tasks in {attempts} attempts ({unknown} timed out)")


Task = TypeVar("Task", bound=Encoding[object] | BoundedEncoding[object])


def generate(
    sampler: Callable[[Random], Task],
    constraint: Predicate,
    *,
    horizon: int,
    size: int,
    seed: int | None = None,
    max_attempts: int | None = None,
    timeout: float | None = None,
    key: Callable[[Task], object] | None = None,
) -> list[Task]:
    """Draw solvable tasks. A timeout anywhere in a candidate's evaluation rejects it.
    Set key for uniqueness, e.g. a function returning a hashable layout specification.
    """
    if not isinstance(constraint, Predicate):
        raise TypeError("use a task predicate such as Requires(profile)")
    if max_attempts is None:
        max_attempts = 100 * size
    if size < 0 or max_attempts < size:
        raise ValueError("expected 0 <= size <= max_attempts")
    rng = Random(seed)
    tasks = []
    seen = set()
    unknown = 0
    for _ in range(max_attempts):
        if len(tasks) == size:
            break
        task = sampler(rng)
        identity = key(task) if key else None
        if key and identity in seen:
            continue
        solver = Solver(task, horizon, timeout=timeout)
        try:
            if solver.solve() is None or not constraint.holds(solver):
                continue
        except TimeoutError:
            unknown += 1
            continue
        tasks.append(task)
        if key:
            seen.add(identity)
    if len(tasks) < size:
        raise PoolExhausted(len(tasks), max_attempts, unknown)
    return tasks
