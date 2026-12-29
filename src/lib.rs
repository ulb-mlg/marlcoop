//! Shared SAT and cooperation logic. A domain supplies successful plans and sparse help literals.
pub mod blocking;
mod certification;
pub use certification::{Certificate, Encoding, certify};
pub mod interdependence;
mod sat;
pub mod sequences;
pub use sat::{SatSolver, SolverError, search};
#[cfg(feature = "python-bindings")]
mod python;

use interdependence::{StaticHelpArc, enumerate_closed_trail_patterns};
use sequences::enumerate_sequence_patterns;
use std::collections::{BTreeMap, BTreeSet};

pub type Literal = i32;
pub type Clause = Vec<Literal>;
pub type AgentId = usize;
/// Missing triples are impossible. Values are signed DIMACS literals.
pub type Events = BTreeMap<(AgentId, AgentId, usize), Literal>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Profile {
    Cooperative,
    Asymmetric,
    Sequential(usize),
    Divergent(usize),
    Convergent(usize),
    Interdependent(usize),
    FullyCoupled,
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Not(Box<Self>),
}

/// A Tseitin builder. Every expression returns a literal equivalent in both directions.
pub struct Formula {
    pub clauses: Vec<Clause>,
    pub n_vars: Literal,
    truth: Literal,
}

impl Formula {
    /// Reserve the domain's existing DIMACS identifiers before allocating auxiliaries.
    pub fn new(reserved: Literal) -> Self {
        assert!((0..i32::MAX).contains(&reserved));
        let truth = reserved + 1;
        Self {
            clauses: vec![vec![truth]],
            n_vars: truth,
            truth,
        }
    }

    pub fn var(&mut self) -> Literal {
        self.n_vars = self
            .n_vars
            .checked_add(1)
            .expect("exhausted DIMACS identifiers");
        self.n_vars
    }

    pub fn any(&mut self, values: impl IntoIterator<Item = Literal>) -> Literal {
        let mut xs = Vec::new();
        for x in values {
            if x == self.truth {
                return x;
            }
            if x != -self.truth {
                xs.push(x);
            }
        }
        match xs.len() {
            0 => -self.truth,
            1 => xs[0],
            _ => {
                let v = self.var();
                self.clauses.extend(xs.iter().map(|&x| vec![-x, v]));
                xs.push(-v);
                self.clauses.push(xs);
                v
            }
        }
    }

    pub fn all(&mut self, values: impl IntoIterator<Item = Literal>) -> Literal {
        -self.any(values.into_iter().map(|x| -x))
    }

    /// Unary counter truncated at the requested threshold.
    pub fn at_least(&mut self, xs: &[Literal], k: usize) -> Literal {
        if k > xs.len() {
            return -self.truth;
        }
        let mut counts = vec![-self.truth; k + 1];
        counts[0] = self.truth;
        for (i, &x) in xs.iter().enumerate() {
            for j in (1..=k.min(i + 1)).rev() {
                let next = self.all([counts[j - 1], x]);
                counts[j] = self.any([counts[j], next]);
            }
        }
        counts[k]
    }

    pub fn at_most(&mut self, xs: &[Literal], k: usize) -> Literal {
        if k >= xs.len() {
            self.truth
        } else {
            -self.at_least(xs, k + 1)
        }
    }

    pub fn exactly_one(&mut self, xs: &[Literal]) -> Literal {
        let any = self.any(xs.iter().copied());
        let at_most_one = self.at_most(xs, 1);
        self.all([any, at_most_one])
    }

    pub fn implies(&mut self, a: Literal, b: Literal) -> Literal {
        self.any([-a, b])
    }
    pub fn iff(&mut self, a: Literal, b: Literal) -> Literal {
        let forward = self.implies(a, b);
        let backward = self.implies(b, a);
        self.all([forward, backward])
    }

    /// Track realizable prefixes. A repeated arc must have reached its preceding
    /// occurrence in an earlier time layer. Different arcs may chain within a layer.
    fn trail(
        &mut self,
        edges: &Events,
        times: &BTreeSet<usize>,
        arcs: &[StaticHelpArc],
        previous: &[Option<usize>],
    ) -> Literal {
        let mut progress = vec![-self.truth; arcs.len() + 1];
        progress[0] = self.truth;
        for &t in times {
            let before = progress.clone();
            for (i, arc) in arcs.iter().enumerate() {
                if let Some(&help) = edges.get(&(arc.helper, arc.beneficiary, t)) {
                    let earlier = previous[i].map_or(self.truth, |j| before[j]);
                    let reached = self.all([progress[i], help, earlier]);
                    progress[i + 1] = self.any([before[i + 1], reached]);
                }
            }
        }
        progress[arcs.len()]
    }

    pub fn profile(&mut self, n: usize, edges: &Events, profile: &Profile) -> Literal {
        use Profile::*;
        match profile {
            Not(p) => return -self.profile(n, edges, p),
            And(a, b) | Or(a, b) => {
                let x = self.profile(n, edges, a);
                let y = self.profile(n, edges, b);
                return if matches!(profile, And(..)) {
                    self.all([x, y])
                } else {
                    self.any([x, y])
                };
            }
            Cooperative => return self.any(edges.values().copied()),
            Sequential(k) | Interdependent(k) => {
                assert!(*k >= 2);
                if *k > edges.len() || (matches!(profile, Interdependent(_)) && *k > n) {
                    return -self.truth;
                }
                let times = edges.keys().map(|&(_, _, t)| t).collect();
                let mut witnesses = Vec::new();
                if matches!(profile, Sequential(_)) {
                    let helpers = edges.keys().map(|&(i, _, _)| i).collect();
                    for pattern in enumerate_sequence_patterns(helpers, n, *k) {
                        witnesses.push(self.trail(
                            edges,
                            &times,
                            &pattern.arcs,
                            &pattern.previous_same_prefix_len,
                        ));
                    }
                } else {
                    let arcs = edges
                        .keys()
                        .map(|&(helper, beneficiary, _)| StaticHelpArc {
                            helper,
                            beneficiary,
                        })
                        .collect();
                    for pattern in enumerate_closed_trail_patterns(arcs, *k) {
                        witnesses.push(self.trail(
                            edges,
                            &times,
                            &pattern.arcs,
                            &pattern.previous_same_prefix_len,
                        ));
                    }
                }
                return self.any(witnesses);
            }
            _ => {}
        }
        let mut pairs = BTreeMap::<_, Vec<_>>::new();
        for (&(i, j, _), &x) in edges {
            pairs.entry((i, j)).or_default().push(x);
        }
        let mut outgoing = vec![vec![]; n];
        let mut incoming = vec![vec![]; n];
        for ((i, j), events) in pairs {
            let v = self.any(events);
            outgoing[i].push(v);
            incoming[j].push(v);
        }
        if matches!(profile, FullyCoupled) {
            if n < 2 || outgoing.iter().any(|row| row.len() != n - 1) {
                return -self.truth;
            }
            return self.all(outgoing.into_iter().flatten());
        }
        let mut terms = Vec::new();
        for i in 0..n {
            terms.push(match profile {
                Asymmetric => {
                    let gives = self.any(outgoing[i].iter().copied());
                    let receives = self.any(incoming[i].iter().copied());
                    self.all([gives, -receives])
                }
                Divergent(k) => self.at_least(&outgoing[i], *k),
                Convergent(k) => self.at_least(&incoming[i], *k),
                _ => unreachable!(),
            });
        }
        self.any(terms)
    }
}
