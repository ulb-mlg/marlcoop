use crate::{Clause, Events, Formula, Profile, SatSolver};
use pyo3::{
    exceptions::{PyTimeoutError, PyValueError},
    prelude::*,
};

#[pyfunction]
fn compile_profile(
    reserved: i32,
    n: usize,
    events: Events,
    name: &str,
    k: usize,
) -> PyResult<(i32, i32, Vec<Clause>)> {
    if !(0..i32::MAX).contains(&reserved)
        || n == 0
        || events.iter().any(|(&(i, j, _), &v)| {
            i >= n || j >= n || i == j || v == 0 || v.unsigned_abs() > reserved as u32
        })
    {
        return Err(PyValueError::new_err("invalid domain literals or agents"));
    }
    use Profile::*;
    let p = match name {
        "Cooperative" => Cooperative,
        "Asymmetric" => Asymmetric,
        "FullyCoupled" => FullyCoupled,
        "Sequential" if k >= 2 => Sequential(k),
        "Interdependent" if k >= 2 => Interdependent(k),
        "Divergent" if k >= 2 => Divergent(k),
        "Convergent" if k >= 2 => Convergent(k),
        _ => return Err(PyValueError::new_err("invalid cooperation profile")),
    };
    let mut f = Formula::new(reserved);
    let literal = f.profile(n, &events, &p);
    Ok((literal, f.n_vars, f.clauses))
}

#[pyclass(unsendable)]
struct Backend(SatSolver);
#[pymethods]
impl Backend {
    #[new]
    fn new() -> Self {
        Self(SatSolver::new())
    }
    fn append(&mut self, clauses: Vec<Clause>) -> PyResult<()> {
        self.0
            .add_clauses(&clauses)
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }
    #[pyo3(signature=(assumptions,timeout=None))]
    fn solve(
        &mut self,
        py: Python,
        assumptions: Vec<i32>,
        timeout: Option<f32>,
    ) -> PyResult<Option<Vec<i32>>> {
        if assumptions.iter().any(|&v| v == 0 || v == i32::MIN) {
            return Err(PyValueError::new_err("invalid assumption"));
        }
        self.0.set_timeout(timeout);
        py.detach(|| self.0.solve(&assumptions))
            .map_err(|e| PyTimeoutError::new_err(e.to_string()))?;
        Ok(self.0.model())
    }
}
#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Backend>()?;
    m.add_function(wrap_pyfunction!(compile_profile, m)?)?;
    Ok(())
}
