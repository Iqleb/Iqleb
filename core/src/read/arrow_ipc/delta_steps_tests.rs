use super::deltas::{DeltaCopies, Message};
use crate::test_support::Xorshift;

fn message(seed: &mut Xorshift, nodes: usize) -> Message {
    Message {
        id: 1,
        is_delta: true,
        bytes: 8,
        copied: 8,
        buffers: 2,
        nodes: (0..nodes).map(|_| seed.next() % 4).collect(),
    }
}

fn charge_steps(count: usize) -> u64 {
    let mut seed = Xorshift(11);
    let mut copies = DeltaCopies::default();
    copies.charge(message(&mut seed, count)).unwrap();
    for _ in 0..count {
        copies.charge(message(&mut seed, 1)).unwrap();
    }
    copies.steps()
}

#[test]
fn delta_charge_steps_grow_linearly_with_the_message_count() {
    let at_n = charge_steps(200);
    let at_8n = charge_steps(1600);
    assert!(at_8n <= 9 * at_n, "{at_n} then {at_8n}");
}
