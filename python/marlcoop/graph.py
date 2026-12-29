from __future__ import annotations

from bisect import bisect_left, bisect_right
from collections.abc import Iterable
from dataclasses import dataclass
from functools import cache

AgentId = int


@dataclass(frozen=True)
class Help:
    """A single `helper -> beneficiary` relationship at one time step."""

    helper: AgentId
    """The agent providing assistance."""
    beneficiary: AgentId
    """The agent receiving assistance."""
    t: int
    """The time step (state index) at which the help occurs."""


@dataclass(frozen=True)
class TimeLayer:
    """All beneficiaries helped by one helper at one time step."""

    t: int
    helper: AgentId
    beneficiaries: tuple[AgentId, ...]

    def edges(self):
        """
        Yield the concrete dependency edges represented by this layer.
        """
        for beneficiary in self.beneficiaries:
            yield Help(self.helper, beneficiary, self.t)


@dataclass(frozen=True)
class AgentVertex:
    """A temporal vertex schedule for one helper agent."""

    agent_id: AgentId
    layers: tuple[TimeLayer, ...] = ()


class TemporalCooperationGraph:
    """
    A Temporal Cooperation Graph (TCG) represents the help dependencies between agents
    over time.

    Layers are grouped by helper, then by time, and beneficiaries in each
    layer are sorted to make trail tie-breaking deterministic.
    """

    def __init__(self, n_agents: int, events: Iterable[Help] = ()):
        if type(n_agents) is not int or n_agents < 1:
            raise ValueError("a graph needs at least one agent")
        self.n_agents = n_agents
        edges = set(events)
        for e in edges:
            if (
                type(e.t) is not int
                or any(type(x) is not int or x < 0 for x in (e.helper, e.beneficiary))
                or max(e.helper, e.beneficiary) >= n_agents
            ):
                raise ValueError(f"invalid help event {e}")
        edges = {e for e in edges if e.helper != e.beneficiary}
        self._edges = tuple(sorted(edges, key=lambda edge: (edge.t, edge.helper, edge.beneficiary)))

        by_helper_time: dict[AgentId, dict[int, set[AgentId]]] = {}
        by_time_helper: dict[int, dict[AgentId, set[AgentId]]] = {}
        edge_ids_by_helper: dict[AgentId, list[int]] = {}

        for edge_id, edge in enumerate(self._edges):
            by_helper_time.setdefault(edge.helper, {}).setdefault(edge.t, set()).add(edge.beneficiary)
            by_time_helper.setdefault(edge.t, {}).setdefault(edge.helper, set()).add(edge.beneficiary)
            edge_ids_by_helper.setdefault(edge.helper, []).append(edge_id)

        agent_ids = range(n_agents)
        self.vertices = {
            agent_id: AgentVertex(
                agent_id,
                tuple(
                    TimeLayer(t, agent_id, tuple(sorted(beneficiaries)))
                    for t, beneficiaries in sorted(by_helper_time.get(agent_id, {}).items())
                ),
            )
            for agent_id in agent_ids
        }
        self._by_time = {
            t: {helper: tuple(sorted(beneficiaries)) for helper, beneficiaries in sorted(by_helper.items())}
            for t, by_helper in sorted(by_time_helper.items())
        }
        self._edge_ids_by_helper = {helper: tuple(edge_ids) for helper, edge_ids in edge_ids_by_helper.items()}
        self._edge_times_by_helper = {
            helper: tuple(self._edges[edge_id].t for edge_id in edge_ids)
            for helper, edge_ids in self._edge_ids_by_helper.items()
        }

    @property
    def edges(self):
        """All temporal dependency edges."""
        return self._edges

    @property
    def n_vertices(self):
        return len(self.vertices)

    @property
    def is_empty(self):
        """Whether the trajectory contains no edge at all."""
        return len(self._edges) == 0

    def flattened_edges(self):
        """Return the set of `(helper, beneficiary)` pairs across all time steps."""
        return {(edge.helper, edge.beneficiary) for edge in self._edges}

    def max_distinct_helpers(self) -> int:
        """Return the greatest number of distinct helpers of one beneficiary."""
        helpers_by_beneficiary: dict[AgentId, set[AgentId]] = {}
        for helper, beneficiary in self.flattened_edges():
            helpers_by_beneficiary.setdefault(beneficiary, set()).add(helper)
        return max((len(helpers) for helpers in helpers_by_beneficiary.values()), default=0)

    def max_distinct_beneficiaries(self) -> int:
        """Return the greatest number of distinct beneficiaries of one helper."""
        beneficiaries_by_helper: dict[AgentId, set[AgentId]] = {}
        for helper, beneficiary in self.flattened_edges():
            beneficiaries_by_helper.setdefault(helper, set()).add(beneficiary)
        return max((len(beneficiaries) for beneficiaries in beneficiaries_by_helper.values()), default=0)

    def asymmetric_edges(self):
        """Return flattened help edges whose helper is never helped by any other agent."""
        edges = self.flattened_edges()
        helped_agents = {beneficiary for _, beneficiary in edges}
        return {(helper, beneficiary) for helper, beneficiary in edges if helper not in helped_agents}

    def has_asymmetric_edge(self):
        """Return whether some helper is never helped by another agent."""
        return len(self.asymmetric_edges()) > 0

    def _edge_ids_after(self, helper: AgentId, t: int, *, strict: bool = False):
        """
        Return outgoing edge ids for `helper` with time `>= t` (or `> t` if `strict`).
        """
        edge_ids = self._edge_ids_by_helper.get(helper, ())
        edge_times = self._edge_times_by_helper.get(helper, ())
        start = bisect_right(edge_times, t) if strict else bisect_left(edge_times, t)
        return edge_ids[start:]

    def _extend_layer(self, t: int, suffixes: dict[int, tuple[int, ...]]):
        """Only simultaneous edges need a used-edge mask. Later layers are already solved."""
        outgoing: dict[int, list[int]] = {}
        for agent in self._by_time[t]:
            ids = self._edge_ids_by_helper[agent]
            times = self._edge_times_by_helper[agent]
            outgoing[agent] = list(ids[bisect_left(times, t) : bisect_right(times, t)])

        @cache
        def extend(agent: int, used: frozenset[int]) -> tuple[int, ...]:
            best = ()
            for edge_id in outgoing.get(agent, ()):
                if edge_id in used:
                    continue
                edge = self._edges[edge_id]
                candidate = (edge_id, *extend(edge.beneficiary, used | {edge_id}))
                if len(candidate) > len(best):
                    best = candidate
            later = suffixes.get(agent, ())
            return later if len(later) > len(best) else best

        result = {agent: extend(agent, frozenset()) for agent in outgoing}
        extend.cache_clear()
        return result

    def longest_trail(self) -> list[Help]:
        """Find a longest time-respecting trail. Cycles within one layer can cost exponential time."""
        suffixes: dict[int, tuple[int, ...]] = {}
        for t in reversed(self._by_time):
            suffixes.update(self._extend_layer(t, suffixes))
        best = max((suffixes[i] for i in sorted(suffixes)), key=len, default=())
        return [self._edges[i] for i in best]

    def longest_trail_length(self):
        """Return the number of edges in the longest temporal trail."""
        return len(self.longest_trail())

    @staticmethod
    def _max_closed_trail_length(order: int) -> int:
        """
        Return the irreducible closed-trail edge bound for an exact support order.
        """
        half_order = order // 2
        if order % 2 == 0:
            return half_order * (half_order + 1)
        return (half_order + 1) * (half_order + 1)

    def closed_trail_of_order(self, order: int) -> list[Help]:
        """
        Return one non-decreasing temporal closed trail with exactly `order` agents.

        Agents and static help arcs may recur. A static arc may recur only at a
        later timestamp, so the search tracks arcs used in the current time
        layer and resets that set whenever time advances.
        """
        if not self._edges or order < 2 or order > len(self.vertices):
            return []

        max_depth = self._max_closed_trail_length(order)
        first_time = self._edges[0].t

        def dfs(
            anchor: AgentId,
            current: AgentId,
            min_t: int | None,
            visited_agents: frozenset[AgentId],
            current_time_arcs: frozenset[tuple[AgentId, AgentId]],
            depth: int,
            path: tuple[Help, ...],
        ) -> tuple[Help, ...] | None:
            """Find an exact-support closed trail below one chronological state."""
            if depth == max_depth:
                return None

            for edge in self._edge_ids_after(current, min_t if min_t is not None else first_time):
                candidate = self._edges[edge]
                if candidate.helper == candidate.beneficiary:
                    continue
                static_arc = (candidate.helper, candidate.beneficiary)
                if candidate.t == min_t:
                    if static_arc in current_time_arcs:
                        continue
                    next_time_arcs = current_time_arcs | {static_arc}
                else:
                    next_time_arcs = frozenset({static_arc})

                next_visited = visited_agents | {candidate.beneficiary}
                if len(next_visited) > order:
                    continue
                next_path = (*path, candidate)
                if candidate.beneficiary == anchor and len(next_visited) == order:
                    return next_path

                found = dfs(
                    anchor,
                    candidate.beneficiary,
                    candidate.t,
                    next_visited,
                    next_time_arcs,
                    depth + 1,
                    next_path,
                )
                if found is not None:
                    return found
            return None

        for anchor in self.vertices:
            found = dfs(anchor, anchor, None, frozenset({anchor}), frozenset(), 0, ())
            if found is not None:
                return list(found)
        return []

    def has_closed_trail_of_order(self, order: int) -> bool:
        return bool(self.closed_trail_of_order(order))

    @property
    def events(self):
        return self._edges

    def satisfies(self, profile):
        return profile.evaluate(self)
