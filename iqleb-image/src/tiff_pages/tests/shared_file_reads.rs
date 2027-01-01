use super::support::*;
use super::*;

enum Step {
    Seek(SeekFrom),
    Read(usize),
}

fn assert_shared_file_matches_cursor(length: u32, steps: &[Step]) {
    let bytes: Vec<u8> = (0..length)
        .map(|i| i.wrapping_mul(31) as u8 ^ (i >> 8) as u8)
        .collect();
    let (_dir, path) = write_fixture(&bytes, "shared.bin");
    let mut shared = SharedFile::new(File::open(path).unwrap());
    let mut reference = Cursor::new(bytes);
    for step in steps {
        match step {
            Step::Seek(target) => assert_eq!(
                shared.seek(*target).ok(),
                reference.seek(*target).ok(),
                "{target:?}"
            ),
            Step::Read(size) => {
                let before = reference.position();
                let mut expected = vec![0; *size];
                let expected_len = reference.read(&mut expected).unwrap();
                let mut actual = vec![0; *size];
                let actual_len = shared.read(&mut actual).unwrap();
                assert!(
                    actual_len <= expected_len && (actual_len > 0) == (expected_len > 0),
                    "read {size} at {before}: {actual_len} of {expected_len}"
                );
                assert_eq!(actual[..actual_len], expected[..actual_len]);
                reference.set_position(before + actual_len as u64);
            }
        }
    }
}

const SHARED_FILE_LENGTH: u64 = 150_000;

#[test]
fn a_shared_file_reads_like_a_file_from_any_position_with_any_buffer() {
    let window = WINDOW as u64;
    for size in [1, 7, 8 * 1024, WINDOW, 2 * WINDOW, 100 * 1024] {
        for at in [
            0,
            window - 1,
            window,
            window + 1,
            40_000,
            SHARED_FILE_LENGTH - 1,
            SHARED_FILE_LENGTH,
            SHARED_FILE_LENGTH + 1,
            SHARED_FILE_LENGTH + 10,
            10 * SHARED_FILE_LENGTH,
        ] {
            assert_shared_file_matches_cursor(
                SHARED_FILE_LENGTH as u32,
                &[
                    Step::Seek(SeekFrom::Start(at)),
                    Step::Read(size),
                    Step::Read(size),
                    Step::Read(size),
                ],
            );
        }
    }
}

#[test]
fn a_shared_file_seeks_like_a_file() {
    let steps = [
        Step::Seek(SeekFrom::End(0)),
        Step::Seek(SeekFrom::End(-100)),
        Step::Read(60),
        Step::Seek(SeekFrom::Current(-60)),
        Step::Read(10),
        Step::Seek(SeekFrom::Current(25_000)),
        Step::Read(WINDOW),
        Step::Seek(SeekFrom::Current(-20_000)),
        Step::Read(100),
        Step::Seek(SeekFrom::End(-149_000)),
        Step::Read(5),
        Step::Seek(SeekFrom::Current(-1_000_000)),
        Step::Seek(SeekFrom::End(-1_000_000)),
        Step::Seek(SeekFrom::Start(3)),
        Step::Seek(SeekFrom::Current(0)),
        Step::Read(5),
        Step::Seek(SeekFrom::End(7)),
        Step::Read(5),
    ];
    assert_shared_file_matches_cursor(SHARED_FILE_LENGTH as u32, &steps);
}

#[test]
fn a_shared_file_shorter_than_its_window_reads_nothing_at_or_past_the_end() {
    for at in [99, 100, 101, 5_000, 20_000] {
        for size in [1, 7, WINDOW, 100 * 1024] {
            assert_shared_file_matches_cursor(
                100,
                &[
                    Step::Seek(SeekFrom::Start(at)),
                    Step::Read(size),
                    Step::Seek(SeekFrom::Start(0)),
                    Step::Read(size),
                    Step::Read(size),
                ],
            );
        }
    }
}

#[test]
fn a_shared_file_alternating_between_far_positions_keeps_returning_the_right_bytes() {
    let mut steps = Vec::new();
    for round in 0..12 {
        for at in [20_000, 100_000, 2, 140_000] {
            steps.push(Step::Seek(SeekFrom::Start(at + round)));
            steps.push(Step::Read(100));
            steps.push(Step::Read(WINDOW));
        }
    }
    assert_shared_file_matches_cursor(SHARED_FILE_LENGTH as u32, &steps);
}
