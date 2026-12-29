//! Specialized incremental negative encodings. Domains retain their own variable stores.
use crate::{
    AgentId, Clause, Literal, interdependence::ClosedTrailPattern, sequences::SequencePattern,
};
use itertools::Itertools;

fn implies(a: Literal, b: Literal) -> Clause {
    vec![-a, b]
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Key {
    /// Whether `helper` is helping `beneficiary` at time step `t`.
    Help {
        helper: AgentId,
        beneficiary: AgentId,
        t: usize,
    },
    /// Whether `helper` helps `beneficiary` at least once through `horizon`.
    PairwiseHelp {
        helper: AgentId,
        beneficiary: AgentId,
        horizon: usize,
    },
    /// Shorthand for "there exists a time step `t` at which `beneficiary` is the beneficiary of `help(h, b, t)`
    /// with `t <= horizon`"
    IsHelped {
        beneficiary: AgentId,
        horizon: usize,
    },
    ProvidesHelp {
        helper: AgentId,
        horizon: usize,
    },
    Asymmetric {
        horizon: usize,
    },
    /// Whether a static sequence pattern prefix is greedily realizable by time `t`.
    SequenceProgress {
        length: usize,
        pattern: usize,
        prefix_len: usize,
        t: usize,
    },
    /// Whether a static interdependence pattern prefix is greedily realizable by time `t`.
    InterdependenceProgress {
        order: usize,
        pattern: usize,
        prefix_len: usize,
        t: usize,
    },
}

pub trait Pool {
    /// Require at least one ordered pair of distinct agents to lack help through `horizon`.
    ///
    /// This is the direct negative encoding of fully coupled cooperation. If every ordered pair has
    /// a summary, one clause `¬r(0,1) ∨ ¬r(0,2) ∨ ...` requires a missing relationship. If there are
    /// fewer than two agents, or any pair has no summary because help is geometrically impossible,
    /// the profile is already false and no restriction is needed.
    ///
    /// Pairwise-help equivalences for the same `horizon` must be generated first.
    fn generate_no_fully_coupled_clauses(&self, n_agents: usize, horizon: usize) -> Vec<Clause> {
        if n_agents < 2 {
            return Vec::new();
        }

        let mut missing_pair = Vec::with_capacity(n_agents * (n_agents - 1));
        for helper in 0..n_agents {
            for beneficiary in 0..n_agents {
                if helper == beneficiary {
                    continue;
                }
                let Some(summary) = self.lookup(Key::PairwiseHelp {
                    helper,
                    beneficiary,
                    horizon,
                }) else {
                    return Vec::new();
                };
                missing_pair.push(-summary);
            }
        }
        vec![missing_pair]
    }

    /// Forbid any agent from being incident to `k` distinct pairwise-help summaries at `horizon`.
    ///
    /// `fixed` selects the endpoint held constant: the emitted clauses then enforce "at most
    /// `k - 1` distinct agents on the varying endpoint". Every clause is one size-`k` combination
    /// of negative pairwise-help literals sharing the fixed endpoint, so the resulting count is
    /// `Σ_anchor C(b_anchor, k)` where `b_anchor` is the number of allocated summaries incident to
    /// that agent in the chosen direction.
    ///
    /// Pairwise-help equivalences for the same `horizon` must be generated first. Nothing is
    /// emitted when `k` is structurally unreachable (`k >= n_agents`) or below the meaningful
    /// threshold (`k < 2`); the latter case is additionally rejected by `ClauseGenerator`.
    fn generate_degree_blocking_clauses(
        &self,
        n_agents: usize,
        horizon: usize,
        k: usize,
        fixed: FixedEndpoint,
    ) -> Vec<Clause> {
        // An agent has at most `n_agents - 1` distinct counterparts, so a threshold at or above
        // the agent count can never be reached and no combination has to be enumerated.
        if k < 2 || k >= n_agents {
            return Vec::new();
        }
        let mut clauses = Vec::new();
        for anchor in 0..n_agents {
            let summaries: Vec<Literal> = (0..n_agents)
                .filter(|&other| other != anchor)
                .filter_map(|other| {
                    let (helper, beneficiary) = match fixed {
                        FixedEndpoint::Helper => (anchor, other),
                        FixedEndpoint::Beneficiary => (other, anchor),
                    };
                    self.lookup(Key::PairwiseHelp {
                        helper,
                        beneficiary,
                        horizon,
                    })
                })
                .collect();
            // Enforce "at most k - 1 counterparts" by forbidding every size-k subset from being
            // true simultaneously. Each subset becomes the clause (¬r₁ ∨ ... ∨ ¬rₖ), while
            // `combinations` ensures that agent order does not produce duplicate clauses.
            clauses.extend(
                summaries
                    .into_iter()
                    .combinations(k)
                    .map(|combination| combination.into_iter().map(|lit| -lit).collect()),
            );
        }
        clauses
    }
    fn lookup(&self, key: Key) -> Option<Literal>;
    fn allocate(&mut self, key: Key) -> Literal;
    fn aux(&mut self) -> Literal;
    fn help_variables_for_pair(
        &self,
        helper: AgentId,
        beneficiary: AgentId,
        horizon: usize,
    ) -> Vec<Literal>;
    fn beneficiary_variables(&self, beneficiary: AgentId, horizon: usize) -> Vec<Literal>;
    fn helper_variables(&self, helper: AgentId, horizon: usize) -> Vec<Literal>;
    fn pairwise_help(&mut self, helper: AgentId, beneficiary: AgentId, horizon: usize) -> Literal {
        self.allocate(Key::PairwiseHelp {
            helper,
            beneficiary,
            horizon,
        })
    }
    fn is_helped(&mut self, beneficiary: AgentId, horizon: usize) -> Literal {
        self.allocate(Key::IsHelped {
            beneficiary,
            horizon,
        })
    }
    fn provides_help_up_to(&mut self, helper: AgentId, horizon: usize) -> Literal {
        self.allocate(Key::ProvidesHelp { helper, horizon })
    }
    fn asymmetric(&mut self, horizon: usize) -> Literal {
        self.allocate(Key::Asymmetric { horizon })
    }
    fn sequence_progress(
        &mut self,
        length: usize,
        pattern: usize,
        prefix_len: usize,
        t: usize,
    ) -> Literal {
        self.allocate(Key::SequenceProgress {
            length,
            pattern,
            prefix_len,
            t,
        })
    }
    fn interdependence_progress(
        &mut self,
        order: usize,
        pattern: usize,
        prefix_len: usize,
        t: usize,
    ) -> Literal {
        self.allocate(Key::InterdependenceProgress {
            order,
            pattern,
            prefix_len,
            t,
        })
    }
}
/// Which endpoint of the directed `helper -> beneficiary` relation is held fixed while grouping
/// pairwise-help summaries into degree-blocking clauses.
///
/// The relation is directed, so `r(i, j, H)` and `r(j, i, H)` are distinct variables. Convergence
/// fixes the beneficiary and varies the helpers; divergence fixes the helper and varies the
/// beneficiaries. Naming the orientation avoids silently swapping the two endpoints.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixedEndpoint {
    /// Group the outgoing summaries of one helper (k-divergence).
    Helper,
    /// Group the incoming summaries of one beneficiary (k-convergence).
    Beneficiary,
}

pub struct Blockers<'a, P: Pool> {
    pub pool: &'a mut P,
    pub n_agents: usize,
}
impl<P: Pool> Blockers<'_, P> {
    /// Encode one pairwise-help summary per geometrically possible directed pair through `horizon`.
    ///
    /// Each summary is equivalent to the disjunction of the pair's materialized help literals in
    /// `0..=horizon`. Pairs without a possible help event are not allocated.
    pub fn generate_pairwise_help_clauses(&mut self, horizon: usize) -> Vec<Clause> {
        let mut clauses = Vec::new();
        for beneficiary in 0..self.n_agents {
            for helper in 0..self.n_agents {
                if helper == beneficiary {
                    continue;
                }
                let help_variables =
                    self.pool
                        .help_variables_for_pair(helper, beneficiary, horizon);
                if help_variables.is_empty() {
                    continue;
                }
                let pairwise_help = self.pool.pairwise_help(helper, beneficiary, horizon);
                let mut forward = Vec::with_capacity(1 + help_variables.len());
                forward.push(-pairwise_help);
                forward.extend(help_variables.iter().copied());
                clauses.push(forward);
                // Backward clauses
                clauses.extend(
                    help_variables
                        .into_iter()
                        .map(|help| implies(help, pairwise_help)),
                );
            }
        }
        clauses
    }

    /// Return assumptions asserting no cooperation at exactly time `t`: no `Help` variable of `t`
    /// holds. Must run after [`Self::generate_help_clauses`] for `t`.
    pub fn assume_no_cooperation_at(&mut self, t: usize) -> Vec<Literal> {
        (0..self.n_agents)
            .permutations(2)
            .filter_map(|agents| {
                self.pool.lookup(Key::Help {
                    helper: agents[0],
                    beneficiary: agents[1],
                    t,
                })
            })
            .map(|help| -help)
            .collect()
    }

    /// Encode `is_helped(beneficiary) <=> OR(help_variables)` over the prefix `0..=horizon`.
    ///
    /// This function must be called for each horizon.
    pub fn generate_is_helped(&mut self, horizon: usize) -> Vec<Clause> {
        let mut clauses = vec![];
        for beneficiary in 0..self.n_agents {
            // Only create the "is_helped" variable if the agent can actually be helped.
            let beneficiary_variables = self.pool.beneficiary_variables(beneficiary, horizon);
            if beneficiary_variables.is_empty() {
                continue;
            }
            let is_helped = self.pool.is_helped(beneficiary, horizon);
            // is_helped <=> OR_{beneficiary variables}
            // 1) Forward: is_helped -> OR_{beneficiary variables}
            let mut forward = Vec::with_capacity(1 + beneficiary_variables.len());
            forward.push(-is_helped);
            forward.extend(beneficiary_variables.iter());
            clauses.push(forward);
            // 2) Backward: b -> is_helped (for all b in beneficiary variables)
            for v in beneficiary_variables {
                clauses.push(implies(v, is_helped));
            }
        }
        clauses
    }

    /// Encode `provides_help(helper) <=> OR(helper_variables)` over the prefix `0..=horizon`.
    ///
    /// This function should be called for each time horizon.
    pub fn generate_provides_help(&mut self, horizon: usize) -> Vec<Clause> {
        let mut clauses = vec![];
        for helper in 0..self.n_agents {
            let helper_variables = self.pool.helper_variables(helper, horizon);
            if helper_variables.is_empty() {
                continue;
            }
            let provides_help = self.pool.provides_help_up_to(helper, horizon);
            // provides_help <=> OR(helper_variables)
            // 1) Forward: provides_help => OR(helper_variables)
            let mut forward = Vec::with_capacity(1 + helper_variables.len());
            forward.push(-provides_help);
            forward.extend(helper_variables.iter());
            clauses.push(forward);
            // 2) Backward: h -> provides_help (for all h in helper variables)
            for v in helper_variables {
                clauses.push(implies(v, provides_help));
            }
        }
        clauses
    }

    /// Encode the global `asymmetric` flag over the prefix `0..=horizon`.
    ///
    /// Asymmetry is defined as: there exists an agent that provides help but is never helped, i.e.
    /// ```text
    /// asymmetric <=> OR_{i in A} (provides_help(i) ∧ ¬is_helped(i))
    /// ```
    pub fn encode_asymmetry(&mut self, horizon: usize) -> Vec<Clause> {
        let asymmetric = self.pool.asymmetric(horizon);
        let mut clauses = Vec::new();
        // Collects one literal per agent-level disjunct of the outer OR.
        let mut disjuncts = Vec::with_capacity(self.n_agents);
        for i in 0..self.n_agents {
            let Some(provides_help) = self.pool.lookup(Key::ProvidesHelp { helper: i, horizon })
            else {
                continue;
            };
            let beneficiary_variables = self.pool.beneficiary_variables(i, horizon);
            // Agents that can never be helped have no `is_helped` variable,
            // therefore `¬is_helped` is always true and the conjunction reduces to `provides_help`.
            if beneficiary_variables.is_empty() {
                clauses.push(implies(provides_help, asymmetric));
                disjuncts.push(provides_help);
                continue;
            }
            // A conjunction cannot appear bare inside a CNF clause, so each disjunct
            // `provides_help(i) ∧ ¬is_helped(i)` is reified into an auxiliary variable `a_i`.
            let is_helped = self
                .pool
                .lookup(Key::IsHelped {
                    beneficiary: i,
                    horizon,
                })
                .expect("is_helped variable not initialized");
            // Reify a_i <=> provides_help(i) ∧ ¬is_helped(i).
            let a = self.pool.aux();
            clauses.push(implies(a, provides_help)); // a -> provides_help
            clauses.push(implies(a, -is_helped)); // a -> ¬is_helped
            clauses.push(vec![-provides_help, is_helped, a]); // provides_help ∧ ¬is_helped -> a
            // Backward: a -> asymmetric.
            clauses.push(implies(a, asymmetric));
            disjuncts.push(a);
        }
        // Forward: asymmetric -> OR a_i. With no disjuncts this is the unit clause `¬asymmetric`,
        // pinning the flag to false since no agent can ever be asymmetrically helped.
        let mut forward = Vec::with_capacity(1 + disjuncts.len());
        forward.push(-asymmetric);
        forward.extend(disjuncts);
        clauses.push(forward);
        clauses
    }

    /// Return the assumption that forbids asymmetric help events.
    pub fn assume_no_asymmetry(&mut self, horizon: usize) -> Vec<Literal> {
        vec![-self.pool.asymmetric(horizon)]
    }

    /// Generate exact-order closed-trail rejection clauses for one time column.
    ///
    /// The private auxiliary states encode greedy timestamp realizability for every proper prefix of
    /// each static, deletion-irreducible rooted pattern. The final transition is emitted directly as a
    /// blocking clause instead of allocating a progress state that would immediately be forced false.
    /// This one-sided (at-most-one) Horn encoding is intentionally suitable only for
    /// `NoInterdependence`: a completed reachable prefix is forbidden at every horizon.
    pub fn generate_interdependence_clauses(
        &mut self,
        t: usize,
        order: usize,
        patterns: &[ClosedTrailPattern],
    ) -> Vec<Clause> {
        let mut clauses = Vec::new();

        for (pattern_index, pattern) in patterns.iter().enumerate() {
            let pattern_len = pattern.arcs.len();
            for (arc_index, arc) in pattern.arcs.iter().enumerate() {
                let prefix_len = arc_index + 1;
                let is_complete = prefix_len == pattern_len;
                if !is_complete {
                    let progress =
                        self.pool
                            .interdependence_progress(order, pattern_index, prefix_len, t);
                    if t > 0 {
                        let previous_time = self.pool.interdependence_progress(
                            order,
                            pattern_index,
                            prefix_len,
                            t - 1,
                        );
                        clauses.push(vec![-previous_time, progress]);
                    }
                }

                let Some(help) = self.pool.lookup(Key::Help {
                    helper: arc.helper,
                    beneficiary: arc.beneficiary,
                    t,
                }) else {
                    continue;
                };
                let mut transition = vec![-help];
                if prefix_len > 1 {
                    transition.push(-self.pool.interdependence_progress(
                        order,
                        pattern_index,
                        prefix_len - 1,
                        t,
                    ));
                }
                if let Some(previous_prefix_len) = pattern.previous_same_prefix_len[arc_index] {
                    if t == 0 {
                        continue;
                    }
                    transition.push(-self.pool.interdependence_progress(
                        order,
                        pattern_index,
                        previous_prefix_len,
                        t - 1,
                    ));
                }
                if !is_complete {
                    transition.push(self.pool.interdependence_progress(
                        order,
                        pattern_index,
                        prefix_len,
                        t,
                    ));
                }
                clauses.push(transition);
            }
        }
        clauses
    }

    /// Generate a sparse Horn encoding that forbids temporal help trails of exactly `length`.
    ///
    /// A progress state means that one static sequence-pattern prefix is temporally realizable by `t`.
    /// Distinct arcs may occur simultaneously, while a repeated static arc additionally requires its
    /// previous occurrence by `t - 1`, preventing reuse of the same temporal help edge. States and
    /// transitions are materialized only when their help literals and predecessor prefixes exist.
    pub fn generate_sequence_clauses(
        &mut self,
        t: usize,
        length: usize,
        patterns: &[SequencePattern],
    ) -> Vec<Clause> {
        let mut clauses = Vec::new();

        for (pattern_index, pattern) in patterns.iter().enumerate() {
            for (arc_index, arc) in pattern.arcs.iter().enumerate() {
                let prefix_len = arc_index + 1;
                let is_complete = prefix_len == length;
                let previous_progress = if prefix_len > 1 {
                    self.pool.lookup(Key::SequenceProgress {
                        length,
                        pattern: pattern_index,
                        prefix_len: prefix_len - 1,
                        t,
                    })
                } else {
                    None
                };
                if prefix_len > 1 && previous_progress.is_none() {
                    continue;
                }

                let repeated_arc_progress = if let Some(previous_prefix_len) =
                    pattern.previous_same_prefix_len[arc_index]
                {
                    if t == 0 {
                        continue;
                    }
                    self.pool.lookup(Key::SequenceProgress {
                        length,
                        pattern: pattern_index,
                        prefix_len: previous_prefix_len,
                        t: t - 1,
                    })
                } else {
                    None
                };
                if pattern.previous_same_prefix_len[arc_index].is_some()
                    && repeated_arc_progress.is_none()
                {
                    continue;
                }

                let help = self.pool.lookup(Key::Help {
                    helper: arc.helper,
                    beneficiary: arc.beneficiary,
                    t,
                });
                let previous_time = (t > 0).then(|| {
                    self.pool.lookup(Key::SequenceProgress {
                        length,
                        pattern: pattern_index,
                        prefix_len,
                        t: t - 1,
                    })
                });
                if help.is_none() && previous_time.flatten().is_none() {
                    continue;
                }

                if !is_complete {
                    let progress =
                        self.pool
                            .sequence_progress(length, pattern_index, prefix_len, t);
                    if let Some(previous_time) = previous_time.flatten() {
                        clauses.push(vec![-previous_time, progress]);
                    }
                    if let Some(help) = help {
                        let mut transition = vec![-help];
                        if let Some(previous_progress) = previous_progress {
                            transition.push(-previous_progress);
                        }
                        if let Some(repeated_arc_progress) = repeated_arc_progress {
                            transition.push(-repeated_arc_progress);
                        }
                        transition.push(progress);
                        clauses.push(transition);
                    }
                } else if let Some(help) = help {
                    let mut blocking = vec![-help];
                    if let Some(previous_progress) = previous_progress {
                        blocking.push(-previous_progress);
                    }
                    if let Some(repeated_arc_progress) = repeated_arc_progress {
                        blocking.push(-repeated_arc_progress);
                    }
                    clauses.push(blocking);
                }
            }
        }
        clauses
    }
}
