use crate::{Clause, Literal};
use std::fmt;
#[derive(Debug)]
pub enum SolverError {
    Backend { reason: String },
}
impl fmt::Display for SolverError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self::Backend { reason } = self;
        f.write_str(reason)
    }
}
impl std::error::Error for SolverError {}

/// An incremental SAT solver (CaDiCaL) speaking the signed-integer (DIMACS) literals produced by
/// a domain encoder.
///
/// Clauses are permanent once added, and every call to [`Self::solve`] may assume a different set
/// of literals, which is how an incremental encoder switches between horizons.
#[derive(Default)]
pub struct SatSolver {
    inner: cadical::Solver<cadical::Timeout>,
    /// The largest variable seen in a clause or an assumption.
    n_vars: usize,
    /// Whether the last call to [`Self::solve`] found a model that no clause invalidated since.
    has_model: bool,
}

impl SatSolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Check that every literal is one CaDiCaL accepts, and track the largest variable.
    fn register(&mut self, literals: &[Literal]) -> Result<(), SolverError> {
        for &literal in literals {
            if literal == 0 || literal == Literal::MIN {
                return Err(SolverError::Backend {
                    reason: format!("invalid literal {literal}"),
                });
            }
            self.n_vars = self.n_vars.max(literal.unsigned_abs() as usize);
        }
        Ok(())
    }

    pub fn add_clause(&mut self, clause: &[Literal]) -> Result<(), SolverError> {
        self.register(clause)?;
        self.inner.add_clause(clause.iter().copied());
        self.has_model = false;
        Ok(())
    }

    pub fn add_clauses<'a>(
        &mut self,
        clauses: impl IntoIterator<Item = &'a Clause>,
    ) -> Result<(), SolverError> {
        for clause in clauses {
            self.add_clause(clause)?;
        }
        Ok(())
    }

    /// Solve the clauses added so far under `assumptions`, which only hold for this call.
    pub fn solve(&mut self, assumptions: &[Literal]) -> Result<bool, SolverError> {
        self.has_model = false;
        self.register(assumptions)?;
        let sat = self
            .inner
            .solve_with(assumptions.iter().copied())
            .ok_or_else(|| SolverError::Backend {
                reason: "the SAT solver was interrupted".to_string(),
            })?;
        self.has_model = sat;
        Ok(sat)
    }

    /// The model found by the last call to [`Self::solve`], as one signed literal per variable from
    /// 1 to the largest variable seen in a clause or an assumption (the same layout as `pysat`'s `get_model()`). A variable whose value
    /// does not matter is reported as false.
    ///
    /// `None` if that call returned `false`, or if a clause was added since.
    pub fn model(&self) -> Option<Vec<Literal>> {
        if !self.has_model {
            return None;
        }
        let model = (1..=self.n_vars as Literal)
            .map(|var| match self.inner.value(var) {
                Some(true) => var,
                _ => -var,
            })
            .collect();
        Some(model)
    }
}

impl SatSolver {
    pub fn set_timeout(&mut self, seconds: Option<f32>) {
        self.inner.set_callbacks(seconds.map(cadical::Timeout::new));
    }
}

/// A domain supplies only new permanent clauses and temporary assumptions per length.
pub fn search(
    lengths: impl IntoIterator<Item = usize>,
    mut encode: impl FnMut(usize) -> (Vec<Clause>, Vec<Literal>),
) -> Result<Option<(usize, Vec<Literal>)>, SolverError> {
    let mut sat = SatSolver::new();
    for length in lengths {
        let (clauses, assumptions) = encode(length);
        sat.add_clauses(&clauses)?;
        if sat.solve(&assumptions)? {
            return Ok(Some((length, sat.model().unwrap())));
        }
    }
    Ok(None)
}
