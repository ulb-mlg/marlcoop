"""Boolean expressions are signed DIMACS integers. Use unary minus for negation."""

from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass

from ._native import Backend, compile_profile
from .profiles import Profile


@dataclass(frozen=True)
class Assignment:
    literals: tuple[int, ...]

    def __getitem__(self, literal: int) -> bool:
        if not 1 <= abs(literal) <= len(self.literals):
            raise IndexError(literal)
        return self.literals[abs(literal) - 1] == literal


class Model:
    """One exact length or a domain-proved bounded encoding. Register help before compiling profiles."""

    def __init__(self, n_agents: int, reserved: int = 0):
        if type(n_agents) is not int or n_agents < 1 or not 0 <= reserved < 2**31 - 1:
            raise ValueError("invalid agent or variable count")
        self.n_agents = n_agents
        self.n_vars = reserved
        self._clauses: list[list[int]] = []
        self._events: dict[tuple[int, int, int], int] = {}
        self._flags: dict[Profile, int] = {}
        self._backend = Backend()
        self.true = self.var()
        self.false = -self.true
        self.require(self.true)

    def var(self) -> int:
        self.n_vars += 1
        return self.n_vars

    def _check(self, literal: int):
        if type(literal) is not int or not 1 <= abs(literal) <= self.n_vars:
            raise ValueError(f"unallocated or invalid literal {literal}")

    def import_cnf(self, n_vars: int, clauses: Iterable[Iterable[int]]) -> int:
        """Reserve a contiguous block for external DIMACS clauses. Return its offset."""
        if n_vars < 0:
            raise ValueError("invalid DIMACS variable count")
        offset = self.n_vars
        self.n_vars += n_vars
        for clause in clauses:
            row = []
            for x in clause:
                if not 0 < abs(x) <= n_vars:
                    raise ValueError("invalid imported literal")
                row.append(x + offset if x > 0 else x - offset)
            self._clauses.append(row)
        return offset

    def add_clause(self, literals: Iterable[int]):
        clause = list(literals)
        for x in clause:
            self._check(x)
        self._clauses.append(clause)

    def add_clauses(self, clauses: Iterable[Iterable[int]]):
        for clause in clauses:
            self.add_clause(clause)

    def require(self, literal: int):
        self.add_clause([literal])

    def any(self, literals: Iterable[int]) -> int:
        xs = set(literals)
        for x in xs:
            self._check(x)
        xs.discard(self.false)
        if not xs:
            return self.false
        if self.true in xs or any(-x in xs for x in xs):
            return self.true
        if len(xs) == 1:
            return xs.pop()
        v = self.var()
        self._clauses.extend([[-x, v] for x in xs])
        self._clauses.append([-v, *xs])
        return v

    def all(self, literals: Iterable[int]) -> int:
        return -self.any(-x for x in literals)

    def implies(self, a: int, b: int) -> int:
        return self.any([-a, b])

    def iff(self, a: int, b: int) -> int:
        return self.all([self.implies(a, b), self.implies(b, a)])

    def choose(self, condition: int, yes: int, no: int) -> int:
        return self.any([self.all([condition, yes]), self.all([-condition, no])])

    def at_least(self, literals: Iterable[int], k: int) -> int:
        xs = list(literals)
        if k <= 0:
            return self.true
        if k > len(xs):
            return self.false
        if k == 1:
            return self.any(xs)
        counts = [self.true] + [self.false] * k
        for i, x in enumerate(xs):
            for j in range(min(i + 1, k), 0, -1):
                counts[j] = self.any([counts[j], self.all([counts[j - 1], x])])
        return counts[k]

    def at_most(self, literals: Iterable[int], k: int) -> int:
        return -self.at_least(literals, k + 1)

    def exactly_one(self, literals: Iterable[int]) -> int:
        xs = list(literals)
        return self.all([self.any(xs), self.at_most(xs, 1)])

    def help(self, helper: int, beneficiary: int, t: int, literal: int):
        """Add a possible cause. All causes for a triple are disjoined. Omitted triples are impossible."""
        if self._flags:
            raise RuntimeError("define all events before compiling profiles")
        self._check(literal)
        key = helper, beneficiary, t
        if min(key) < 0 or max(helper, beneficiary) >= self.n_agents or helper == beneficiary:
            raise ValueError(f"invalid help triple {key}")
        if literal != self.false:
            self._events[key] = self.any([self._events.get(key, self.false), literal])

    def graph(self, assignment: Assignment):
        """Read the actual help triples from a satisfying assignment."""
        from .graph import Help, TemporalCooperationGraph

        return TemporalCooperationGraph(self.n_agents, (Help(*k) for k, v in self._events.items() if assignment[v]))

    def atom(self, p: Profile) -> int:
        literal, self.n_vars, clauses = compile_profile(
            self.n_vars, self.n_agents, self._events, type(p).__name__, getattr(p, "k", 0)
        )
        self._clauses.extend(clauses)
        return literal

    def profile(self, p: Profile) -> int:
        if p not in self._flags:
            self._flags[p] = p.compile(self)
        return self._flags[p]

    def solve(self, assumptions: Iterable[int] = (), *, timeout: float | None = None) -> Assignment | None:
        """Return None only for UNSAT. Assumptions hold for one call."""
        if timeout is not None and timeout <= 0:
            raise TimeoutError("SAT budget exhausted")
        xs = list(assumptions)
        for x in xs:
            self._check(x)
        self._backend.append(self._clauses)
        self._clauses.clear()
        answer = self._backend.solve(xs, timeout)
        if answer is None:
            return None
        return Assignment(tuple(answer) + tuple(-i for i in range(len(answer) + 1, self.n_vars + 1)))
