use std::iter::StepBy;
use std::ops::Range;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const SHARD: &str = "IQLEB_TEST_SHARD";
const POSITIONS_PER_PIECE: usize = 32;
static ONE_SWEEP: Mutex<()> = Mutex::new(());

pub fn for_each<T: Sync>(items: &[T], work: impl Fn(&T) + Sync) {
    let workers = workers();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers.min(items.len()) {
            scope.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    work(item);
                }
            });
        }
    });
}

pub fn for_each_position<T: Sync, P: Iterator<Item = usize>>(
    items: &[T],
    positions: impl Fn(&T) -> P,
    work: impl Fn(&T, &[usize]) + Sync,
) {
    let mut pieces = Vec::new();
    for item in items {
        let all: Vec<usize> = positions(item).collect();
        pieces.extend(
            all.chunks(POSITIONS_PER_PIECE)
                .map(|piece| (item, piece.to_vec())),
        );
    }
    for_each(&pieces, |(item, piece)| work(item, piece));
}

pub fn file_len(path: &Path) -> usize {
    std::fs::metadata(path).expect("fixture").len() as usize
}

pub fn in_processes(
    test: &str,
    items: Range<usize>,
    work: impl FnOnce(StepBy<Range<usize>>) -> usize,
) -> Option<usize> {
    if let Ok(shard) = std::env::var(SHARD) {
        let (shard, shards) = shard.split_once('/').expect("shard of shards");
        let first = items.start + shard.parse::<usize>().expect("shard");
        let counted = work((first..items.end).step_by(shards.parse().expect("shards")));
        println!("{SHARD}={counted}");
        return None;
    }
    let _one_sweep = ONE_SWEEP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let shards = workers();
    let children: Vec<_> = (0..shards)
        .map(|shard| {
            Command::new(std::env::current_exe().expect("test binary"))
                .args([test, "--exact", "--nocapture"])
                .env(SHARD, format!("{shard}/{shards}"))
                .env("RUST_BACKTRACE", "0")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("start shard")
        })
        .collect();
    let mut counted = 0;
    let failures: Vec<String> = children
        .into_iter()
        .enumerate()
        .filter_map(|(shard, child)| {
            let output = child.wait_with_output().expect("wait for shard");
            let text = String::from_utf8_lossy(&output.stdout);
            let count = text
                .split_once(&format!("{SHARD}="))
                .and_then(|(_, rest)| rest.lines().next()?.parse::<usize>().ok());
            counted += count.unwrap_or(0);
            let passed = output.status.success() && text.contains("test result: ok. 1 passed");
            (!passed || count.is_none()).then(|| {
                format!(
                    "shard {shard}/{shards} of {test}\n{text}{}",
                    String::from_utf8_lossy(&output.stderr)
                )
            })
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Some(counted)
}

fn workers() -> usize {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    bounded_workers(cpus, std::env::var("IQLEB_TEST_WORKERS").ok().as_deref())
}

pub fn bounded_workers(cpus: usize, setting: Option<&str>) -> usize {
    setting
        .and_then(|value| value.parse::<usize>().ok())
        .map_or(cpus, |limit| limit.clamp(1, cpus))
}
