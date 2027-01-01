use super::*;

fn callback(resources: &ResourceArbiter) -> CallbackGuard<'_> {
    resources.state.lock().unwrap().callbacks += 1;
    CallbackGuard(resources)
}

#[test]
fn a_finished_callback_restarts_the_deadline_and_a_blocked_one_ends_it() {
    let resources = ResourceArbiter::new(1, FILE_FLOOR);
    let finishing = callback(&resources);
    let _blocked = callback(&resources);
    let mut deadline = None;
    let mut waits = || {
        let state = resources.state.lock().unwrap();
        resources.wait(state, &mut deadline).is_some()
    };
    assert!(waits());
    drop(finishing);
    assert!(waits());
    assert!((0..100).any(|_| !waits()));
}
