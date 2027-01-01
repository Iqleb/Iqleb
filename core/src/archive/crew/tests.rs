use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::Crew;
use crate::cancel::ConversionCancellation;

type Pack = fn(Vec<u8>, &super::Halt) -> io::Result<Vec<u8>>;

fn crew(jobs: usize) -> (Crew<Vec<u8>>, ConversionCancellation) {
    let cancellation = ConversionCancellation::new();
    let mut crew = Crew::default();
    crew.allot(jobs, &cancellation);
    (crew, cancellation)
}

#[test]
fn blocks_leave_in_order_and_no_more_run_than_allotted() {
    static RUNNING: AtomicUsize = AtomicUsize::new(0);
    static MOST: AtomicUsize = AtomicUsize::new(0);
    let (mut crew, _) = crew(3);
    let mut out = Vec::new();
    for at in 0..40_u8 {
        crew.push(
            vec![at],
            |block, _| {
                MOST.fetch_max(RUNNING.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(u64::from(block[0]) * 7 % 5));
                RUNNING.fetch_sub(1, Ordering::SeqCst);
                Ok(block)
            },
            &mut |bytes: Vec<u8>| {
                out.extend_from_slice(&bytes);
                Ok(())
            },
        )
        .unwrap();
        assert!(crew.queue.len() <= 6);
    }
    crew.drain(&mut |bytes: Vec<u8>| {
        out.extend_from_slice(&bytes);
        Ok(())
    })
    .unwrap();
    assert_eq!(out, (0..40).collect::<Vec<u8>>());
    assert!(MOST.load(Ordering::SeqCst) <= 3);
}

#[test]
fn a_smaller_allotment_waits_for_the_workers_it_no_longer_covers() {
    static ENDED: AtomicUsize = AtomicUsize::new(0);
    let (mut crew, cancellation) = crew(4);
    for _ in 0..4 {
        crew.push(
            vec![0],
            |_, _| {
                std::thread::sleep(Duration::from_millis(300));
                ENDED.fetch_add(1, Ordering::SeqCst);
                Ok(Vec::new())
            },
            &mut |_| Ok(()),
        )
        .unwrap();
    }
    crew.allot(1, &cancellation);
    assert!(ENDED.load(Ordering::SeqCst) >= 3);
}

#[test]
fn a_panicking_or_failing_worker_ends_the_run_with_an_error() {
    let packs: [Pack; 2] = [
        |_, _| panic!("a broken packer"),
        |_, _| Err(io::Error::other("a failed packer")),
    ];
    for pack in packs {
        let (mut crew, _) = crew(1);
        let pushed = (0..4).try_for_each(|_| crew.push(vec![0], pack, &mut |_| Ok(())));
        assert!(pushed.is_err());
    }
}

#[test]
fn cancelling_or_dropping_stops_the_workers() {
    static STOPPED: AtomicUsize = AtomicUsize::new(0);
    let pack = |_: Vec<u8>, halt: &super::Halt| loop {
        if let Err(error) = halt.check() {
            STOPPED.fetch_add(1, Ordering::SeqCst);
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let (mut cancelled, cancellation) = crew(2);
    cancelled.push(vec![0], pack, &mut |_| Ok(())).unwrap();
    cancellation.cancel();
    assert!(cancelled.drain(&mut |_| Ok(())).is_err());
    let (mut dropped, _) = crew(2);
    dropped.push(vec![0], pack, &mut |_| Ok(())).unwrap();
    dropped.push(vec![0], pack, &mut |_| Ok(())).unwrap();
    drop(dropped);
    assert_eq!(STOPPED.load(Ordering::SeqCst), 3);
}
