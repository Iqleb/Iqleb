use super::*;

#[test]
fn abandoning_receiver_disconnects_before_joining_worker() {
    let (sender, receiver) = mpsc::sync_channel(1);
    let (first_sent_tx, first_sent_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        sender.send(Err(downstream_gone())).unwrap();
        first_sent_tx.send(()).unwrap();
        let _ = sender.send(Err(downstream_gone()));
    });
    first_sent_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();

    let batches = ReceiverIter {
        receiver: Some(receiver),
        worker: Some(worker),
    };
    let (dropped_tx, dropped_rx) = mpsc::channel();
    std::thread::spawn(move || {
        drop(batches);
        let _ = dropped_tx.send(());
    });

    dropped_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .expect("dropping an abandoned receiver must not deadlock");
}

#[test]
fn exhausting_receiver_rethrows_worker_panic() {
    let (sender, receiver) = mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        drop(sender);
        panic!("intentional pass-2 worker panic");
    });
    let mut batches = ReceiverIter {
        receiver: Some(receiver),
        worker: Some(worker),
    };

    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = batches.next();
    }));
    assert!(
        panic.is_err(),
        "ordinary exhaustion must distinguish a worker panic from clean EOF"
    );
}
