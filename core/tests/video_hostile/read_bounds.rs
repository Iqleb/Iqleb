use iqleb_core::video::{open_demuxer, CodecError, Demuxer, VideoLimits};

use super::support::*;

const SAMPLE: usize = 256 << 10;

fn run(count: usize) -> (u64, u64, Option<CodecError>) {
    let mut mp4 = Mp4::samples(1, SAMPLE);
    mp4.stts = vec![(count as u32, 40)];
    mp4.sizes = Sizes::Constant {
        size: SAMPLE as u32,
        count: count as u32,
    };
    mp4.chunks = Some(vec![Mp4::payload_offset(); count]);
    let bytes = mp4.build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp4");
    std::fs::write(&path, &bytes).unwrap();
    let mut demuxer = open_demuxer(&path, &VideoLimits::default()).unwrap();
    let mut read = 0;
    let failure = loop {
        match demuxer.next_packet() {
            Ok(Some(packet)) => read += packet.data.len() as u64,
            Ok(None) => break None,
            Err(error) => break Some(error),
        }
    };
    (bytes.len() as u64, read, failure)
}

#[test]
fn mp4_sample_reads_stay_within_the_file_size() {
    let ceiling = |input: u64| (input * 500).max(64 << 20);
    let small = 200;
    let (input, read, failure) = run(small);
    assert!(failure.is_none(), "{failure:?}");
    assert!(read <= ceiling(input), "{read}");
    let (input, read, failure) = run(small * 8);
    assert!(read <= ceiling(input), "{read}");
    assert!(
        matches!(failure, Some(CodecError::Damaged(_))),
        "{failure:?}"
    );
}
