# marlcoop

Analyse help in recorded multi-agent trajectories, certify cooperation requirements with SAT, and filter task proposals. Python 3.10+ and Rust 2024. The Python package includes a PyO3 extension backed by CaDiCaL.

## Getting started

Install with `pip install marlcoop` for Python or `cargo add marlcoop` for Rust.

For development, run `uv sync` from this checkout, then `uv run python`. A Rust toolchain, a C++ compiler, and Python development headers are needed to build from source. The library has no environment dependency.

```python
import marlcoop as coop

g = coop.TCG(n_agents=3, events=[coop.Help(0, 1, 4), coop.Help(1, 0, 9)])
assert g.satisfies(coop.seq(2) & coop.inter(2))
assert not g.satisfies(coop.fully())  # Agent 2 is isolated
assert coop.asym() == coop.Asymmetric()
```

A Temporal Cooperation Graph keeps each distinct (helper, beneficiary, time) triple once. Self-help is excluded. Agent IDs start at zero. Trails may revisit agents and use distinct events at the same time. They cannot reuse a timed edge.

| Predicate | Meaning |
|---|---|
| `coop()` | At least one event |
| `asym()` | Some helper never receives help |
| `seq(k)` | A time-respecting trail of at least k edges |
| `div(k)` | One helper assists at least k distinct beneficiaries |
| `conv(k)` | One beneficiary receives help from at least k distinct helpers |
| `inter(k)` | A closed time-respecting trail involves exactly k distinct agents |
| `fully()` | At least two agents and every distinct ordered pair occurs |

Thresholds start at two. Use `&`, `|`, and `~` on profiles. The same profile objects work for concrete graphs and symbolic queries.

## Implementing a task

The following complete example has a shortcut requiring help at step 1 and a three-step detour. The encoder defines the successful trajectories (B), their assistance events (H), and how to read a satisfying assignment. The library supplies the profile formula (C) and runs the solver.

```python
import marlcoop as coop

# Shortcut satisfies the coop.Encoding protocol by defining n_agents and encode().
# No explicit inheritance is needed.
class Shortcut:
    n_agents: int = 2

    def encode(self, model: coop.Model, length: int):
        holds, crosses = model.var(), model.var()
        model.add_clause([-crosses, holds])  # raw CNF
        model.help(0, 1, 1, model.all([holds, crosses]))
        if length == 1:
            model.require(crosses)
        elif length == 3:
            model.require(-crosses)
            model.require(-holds)
        else:
            model.add_clause([])  # no successful trajectory of this length
        return lambda assignment: ["cross"] if assignment[crosses] else ["walk"] * 3

task = Shortcut()
assert coop.Solver(task, horizon=2).requires(coop.asym())
cert = coop.certify(task, coop.asym(), horizon=3)
assert cert.solvable and cert.admits and not cert.requires
assert cert.witness == ["cross"]
assert cert.counterexample == ["walk", "walk", "walk"]
```

- `encode(model, length)` must describe every successful trajectory of exactly that length and exclude unsuccessful ones. The solver tries lengths from zero or the domain's sound `lower_bound` through the horizon.
- Alternatively, implement `encode_bounded(model, horizon)` covering **all** successful lengths in one formula. Terminal padding must preserve the goal and all events. Remove padding in the decoder. A bounded witness need not be shortest.
- All actions in the example are joint action labels. Real decoders can return arbitrary plan types except `None`. Keep task inputs fixed for the lifetime of a solver.
- Call `model.help(i, j, t, literal)` once per possible cause. Causes for the same triple are disjoined. Omitted triples are impossible. Resolve retrospective credit using the whole trace before compiling any profile. Use `model.graph(assignment)` to check the event encoding against independent replay.
- Literals are signed nonzero DIMACS integers. Use unary minus on literals. `any`, `all`, `implies`, `iff`, `choose`, `at_least`, `at_most`, and `exactly_one` return equivalent literals. Assert expressions with `require`. For external clauses, `import_cnf(n_vars, clauses)` returns the offset of the imported block.
- An unsolvable task neither admits nor requires a profile. `solve` returns a plan or `None` and raises `TimeoutError` on interruption. `certify` retains established facts and uses `None` for unknown truth values. Timeouts are cooperative. Encoding itself and decoding cannot be interrupted mid-call. Large thresholds and dense simultaneous help can make trail enumeration expensive.
- Certificates are conditional on the supplied encoding. Verify both polarities against exhaustive enumeration on tiny tasks and replay decoded witnesses. A certificate contains query results and plans, without an independently checkable UNSAT proof.

## Certified pools

```python
import marlcoop as coop
from marl_escape import EscapeSampler

pool = coop.generate(
    EscapeSampler(height=2, width=5),
    coop.canonical(coop.inter(2)),
    horizon=11, size=2, seed=12, max_attempts=10,
    key=lambda task: (task.rows, task.doors),
)
```

Run this example with `uv run python` from the sibling [marl-escape](https://github.com/ULB-MLG/marl-escape) checkout so both packages are available. A sampler takes a seeded `random.Random` and returns a candidate. Generation always filters out unsolvable tasks. Supply a hashable key for uniqueness. Exhausting the proposal budget raises `PoolExhausted`, including the number of timeouts. An interrupted query never counts as a negative result.

Combine task predicates separately from trajectory predicates. For example, `Requires(seq(2)) & ~Requires(inter(2))` allows optional reciprocal solutions, while `~Admits(inter(2))` forbids them. The canonical helper compares the five thesis profiles and allows the sequential co-requirement of interdependent-2.

## Rust and development

Implement the `Encoding` trait and call `marlcoop::certify` for exact-length models. `Formula` builds Boolean clauses and compiles profiles, `SatSolver` accepts incremental clauses and assumptions, and `search` consumes domain-provided deltas. The `blocking` module provides optimized negative-only encodings. See `tests/profiles.rs` for a Rust example.

```sh
timeout 60 cargo test --features python-bindings -- --format terse
timeout 60 uv run pytest -q
```

The graph algorithms, pattern enumeration, specialized blockers, and SAT wrapper were adapted from Yannick Molinghen's Laser Learning Environment. See the accompanying licence.

[Multi-Agent Reinforcement Learning at the ULB Machine Learning Group](https://github.com/ULB-MLG/marl)

## Releases

Set the package version in Cargo.toml, run `cargo check` to refresh Cargo.lock and commit both changes on `main`. Push a matching tag, e.g. `v0.1.0` or `v0.2.0-rc-1`. Maturin converts the latter to `0.2.0rc1` on PyPI. Use increasing candidate numbers without leading zeroes.

The release workflow verifies ancestry and version, runs Rust and Python tests, builds wheels and the source distribution, and checks the crate with a dry run. Both publications require all those jobs to pass. The `crates-io` environment uses `CARGO_REGISTRY_TOKEN`. Register the `pypi` environment and `release.yaml` as a PyPI trusted publisher. If only one publication fails, rerun the failed jobs.
