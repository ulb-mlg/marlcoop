//! Exact-length domains can use the full certification procedure directly from Rust.
use crate::{Events, Formula, Literal, Profile, SatSolver, SolverError};

pub trait Encoding {
    type Plan;
    type Error: From<SolverError>;

    fn n_agents(&self) -> usize;
    fn lower_bound(&self) -> usize {
        0
    }

    /// Return B and H for exactly this many transitions, including the goal.
    /// Each event must be equivalent to its domain definition in every satisfying model.
    fn encode(&mut self, length: usize) -> Result<(Formula, Events), Self::Error>;
    fn decode(&self, length: usize, model: &[Literal]) -> Result<Self::Plan, Self::Error>;
}

#[derive(Debug)]
pub struct Certificate<P> {
    pub profile: Profile,
    pub horizon: usize,
    pub witness: Option<P>,
    pub counterexample: Option<P>,
}

impl<P> Certificate<P> {
    pub fn solvable(&self) -> bool {
        self.admits() || self.counterexample.is_some()
    }
    pub fn admits(&self) -> bool {
        self.witness.is_some()
    }
    pub fn requires(&self) -> bool {
        self.admits() && self.counterexample.is_none()
    }
}

/// Search both polarities at each length. Interruptions propagate as errors.
pub fn certify<D: Encoding>(
    domain: &mut D,
    horizon: usize,
    profile: &Profile,
) -> Result<Certificate<D::Plan>, D::Error> {
    let mut result = Certificate {
        profile: profile.clone(),
        horizon,
        witness: None,
        counterexample: None,
    };
    for t in domain.lower_bound()..=horizon {
        let (mut f, events) = domain.encode(t)?;
        let flag = f.profile(domain.n_agents(), &events, profile);
        let mut sat = SatSolver::new();
        sat.add_clauses(&f.clauses)?;
        for (slot, assumption) in [
            (&mut result.witness, flag),
            (&mut result.counterexample, -flag),
        ] {
            if slot.is_none() && sat.solve(&[assumption])? {
                *slot = Some(domain.decode(t, &sat.model().expect("SAT result has a model"))?);
            }
        }
        if result.admits() && result.counterexample.is_some() {
            break;
        }
    }
    Ok(result)
}
