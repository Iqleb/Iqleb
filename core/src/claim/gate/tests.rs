use super::*;

#[test]
fn a_dropped_sweep_gate_is_free_while_a_duplicate_descriptor_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let gate = SweepGate::enter(dir.path()).unwrap();
    let _inherited = gate.0.as_ref().unwrap().try_clone().unwrap();
    drop(gate);
    assert!(SweepGate::enter(dir.path()).is_some());
}
