"""Immutable trajectory predicates shared by analysis and certification."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from operator import and_, or_

from .graph import TemporalCooperationGraph


class Profile:
    def __and__(self, other: Profile):
        return _Binary(self, other, and_)

    def __or__(self, other: Profile):
        return _Binary(self, other, or_)

    def __invert__(self):
        return _Negated(self)

    def evaluate(self, graph: TemporalCooperationGraph) -> bool:
        raise NotImplementedError

    def compile(self, model):
        return model.atom(self)


@dataclass(frozen=True)
class _Binary(Profile):
    left: Profile
    right: Profile
    op: Callable[[bool, bool], bool]

    def evaluate(self, graph):
        return self.op(self.left.evaluate(graph), self.right.evaluate(graph))

    def compile(self, model):
        combine = model.all if self.op is and_ else model.any
        return combine([model.profile(self.left), model.profile(self.right)])


@dataclass(frozen=True)
class _Negated(Profile):
    profile: Profile

    def evaluate(self, graph):
        return not self.profile.evaluate(graph)

    def compile(self, model):
        return -model.profile(self.profile)


@dataclass(frozen=True)
class Cooperative(Profile):
    def evaluate(self, graph):
        return not graph.is_empty


@dataclass(frozen=True)
class Asymmetric(Profile):
    def evaluate(self, graph):
        return graph.has_asymmetric_edge()


@dataclass(frozen=True)
class FullyCoupled(Profile):
    def evaluate(self, graph):
        n = graph.n_agents
        return n >= 2 and len(graph.flattened_edges()) == n * (n - 1)


@dataclass(frozen=True)
class _Threshold(Profile):
    k: int

    def __post_init__(self):
        if type(self.k) is not int or self.k < 2:
            raise ValueError("k must be an integer of at least two")


class Sequential(_Threshold):
    def evaluate(self, graph):
        return graph.longest_trail_length() >= self.k


class Interdependent(_Threshold):
    def evaluate(self, graph):
        return graph.has_closed_trail_of_order(self.k)


class Divergent(_Threshold):
    def evaluate(self, graph):
        return graph.max_distinct_beneficiaries() >= self.k


class Convergent(_Threshold):
    def evaluate(self, graph):
        return graph.max_distinct_helpers() >= self.k
