use marlcoop::{Formula, Profile, SatSolver};

#[test]
fn profile_literals_work_in_both_polarities() {
    let mut f = Formula::new(2);
    let edges = [((0, 1, 1), 1), ((1, 0, 1), 2)].into_iter().collect();
    let seq = f.profile(3, &edges, &Profile::Sequential(2));
    let full = f.profile(3, &edges, &Profile::FullyCoupled);
    let mut sat = SatSolver::new();
    sat.add_clauses(&f.clauses).unwrap();
    assert!(sat.solve(&[1, 2, seq, -full]).unwrap());
    assert!(!sat.solve(&[1, 2, -seq]).unwrap());
    assert!(!sat.solve(&[1, -2, seq]).unwrap());
    assert!(!sat.solve(&[full]).unwrap());
}

struct TwoLengths;
impl marlcoop::Encoding for TwoLengths {
    type Plan = usize;
    type Error = marlcoop::SolverError;
    fn n_agents(&self) -> usize {
        2
    }
    fn encode(&mut self, length: usize) -> Result<(Formula, marlcoop::Events), Self::Error> {
        let mut f = Formula::new(0);
        let mut events = marlcoop::Events::new();
        match length {
            1 => {
                events.insert((0, 1, 1), f.all([]));
            }
            3 => {}
            _ => f.clauses.push(vec![]),
        }
        Ok((f, events))
    }
    fn decode(&self, length: usize, _: &[i32]) -> Result<usize, Self::Error> {
        Ok(length)
    }
}

#[test]
fn distinguishes_unsolvable_required_and_optional() {
    let p = Profile::Cooperative;
    let c = marlcoop::certify(&mut TwoLengths, 0, &p).unwrap();
    assert!(!c.solvable() && !c.requires());
    assert!(
        marlcoop::certify(&mut TwoLengths, 2, &p)
            .unwrap()
            .requires()
    );
    let c = marlcoop::certify(&mut TwoLengths, 3, &p).unwrap();
    assert!(c.admits() && !c.requires());
    assert_eq!(c.witness, Some(1));
    assert_eq!(c.counterexample, Some(3));
}
