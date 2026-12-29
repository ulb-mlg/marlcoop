from itertools import product

import marlcoop as coop
import pytest


def test_graph():
    assert coop.seq(2) == coop.Sequential(2)
    assert coop.asym() == coop.Asymmetric()
    assert len({coop.div(2), coop.Divergent(2)}) == 1
    graph = coop.TCG(3, [coop.Help(0, 1, 1), coop.Help(1, 0, 1)] * 2)
    assert len(graph.events) == 2
    assert graph.satisfies(coop.inter(2) & coop.seq(2) & ~coop.fully())
    assert not graph.satisfies(coop.seq(3))
    assert not coop.TCG(3, []).satisfies(coop.inter(2))
    with pytest.raises(ValueError):
        coop.seq(1)


def test_truth_tables():
    profiles = [
        coop.coop(),
        coop.asym(),
        coop.seq(2),
        coop.seq(3),
        coop.inter(2),
        coop.inter(3),
        coop.div(2),
        coop.conv(2),
        coop.fully(),
        coop.asym() | ~coop.seq(2),
    ]
    model = coop.Model(3)
    triples = [(0, 1, 0), (1, 0, 0), (1, 2, 0), (2, 0, 0), (0, 1, 1), (0, 2, 1), (2, 1, 2)]
    values = [model.var() for _ in triples]
    for key, v in zip(triples, values):
        model.help(*key, v)
    flags = [model.profile(p) for p in profiles]
    for bits in product([True, False], repeat=len(values)):
        graph = coop.TCG(3, [coop.Help(*key) for key, on in zip(triples, bits) if on])
        assignment = model.solve([v if on else -v for on, v in zip(bits, values)])
        assert assignment is not None
        assert [assignment[v] for v in flags] == [graph.satisfies(p) for p in profiles]


def test_model():
    m = coop.Model(1)
    a, b, c = [m.var() for _ in range(3)]
    m.add_clause([a, b])
    m.require(m.exactly_one([a, b, c]))
    m.require(m.implies(a, c))
    assert m.solve()[b]
    assert m.solve([-b]) is None
    assert m.solve([m.at_most([a, b, c], 0)]) is None
    with pytest.raises(ValueError):
        m.add_clause([0])


class TwoPlans:
    n_agents = 2

    def encode(self, m, length):
        if length not in (1, 3):
            m.add_clause([])
        if length == 1:
            m.help(0, 1, 1, m.true)
        return lambda assignment: [0] * length


def test_bounded():
    task = TwoPlans()
    assert coop.Solver(task, 0).certify(coop.coop()).solvable is False
    assert coop.Solver(task, 2).requires(coop.asym())
    cert = coop.Solver(task, 3).certify(coop.asym())
    assert cert.admits and not cert.requires
    assert len(cert.witness) == 1 and len(cert.counterexample) == 3
    assert not coop.Solver(task, 3).admits(coop.inter(2))
    assert coop.Solver(task, 3, timeout=0).certify(coop.coop()).requires is None


def test_interrupted_certification_retains_witness():
    class Interrupted(TwoPlans):
        def encode(self, m, length):
            if length == 2:
                raise TimeoutError
            return super().encode(m, length)

    cert = coop.certify(Interrupted(), coop.asym(), horizon=3)
    assert cert.witness == [0] and cert.solvable and cert.admits
    assert cert.admits_complement is None and cert.requires is None


def test_generation():
    task = TwoPlans()
    optional = coop.Admits(coop.asym()) & ~coop.Requires(coop.asym())
    assert coop.generate(lambda rng: task, optional, horizon=3, size=1, seed=5) == [task]
    with pytest.raises(coop.PoolExhausted):
        coop.generate(lambda rng: task, ~coop.Requires(coop.asym()), horizon=3, size=1, timeout=0, max_attempts=1)
    with pytest.raises(coop.PoolExhausted):
        coop.generate(lambda rng: task, ~coop.Requires(coop.asym()), horizon=0, size=1, max_attempts=1)


def test_long_episode_is_iterative_across_timestamps():
    graph = coop.TCG(2, (coop.Help(i % 2, 1 - i % 2, i) for i in range(1500)))
    assert graph.satisfies(coop.seq(2))
    assert graph.longest_trail_length() == 1500


def test_full_coupling_and_cardinality_are_equivalences():
    m = coop.Model(2)
    a, b, c = [m.var() for _ in range(3)]
    m.help(0, 1, 1, a)
    m.help(0, 1, 1, b)
    m.help(1, 0, 1, c)
    flags = [
        m.profile(coop.fully()),
        m.profile(coop.inter(2)),
        m.profile(coop.seq(2)),
        m.exactly_one([a, b, c]),
        m.at_least([a, b, c], 2),
    ]
    for bits in product([True, False], repeat=3):
        fixed = [v if on else -v for on, v in zip(bits, [a, b, c])]
        expected = [(bits[0] or bits[1]) and bits[2]] * 3 + [sum(bits) == 1, sum(bits) >= 2]
        for flag, value in zip(flags, expected):
            assert m.solve([*fixed, -flag if value else flag]) is None
