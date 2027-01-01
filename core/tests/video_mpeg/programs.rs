use iqleb_core::video::{Codec, Container, StreamKind, VideoLimits, VideoNote};

use super::support::*;
use super::ts_edit::Ts;

const BASE: &str = "ts-h264-aac-adts.ts";
const OTHER_PMT: u16 = 0x1100;
const OTHER_STREAMS: [(u8, u16); 3] = [(0x1B, 0x300), (0x81, 0x301), (0x03, 0x302)];

fn base() -> Ts {
    Ts::parse(&std::fs::read(fixture(BASE)).unwrap())
}

fn clean() -> Read {
    read_all(&fixture(BASE), &VideoLimits::default()).unwrap()
}

fn two_programs(pmt_first: bool) -> Ts {
    let mut ts = base();
    let chosen = (ts.program_number(), ts.pmt_pid());
    ts.set_programs(&[chosen, (chosen.0 + 1, OTHER_PMT)]);
    let other = ts.pmt_unit(OTHER_PMT, chosen.0 + 1, 0, &OTHER_STREAMS);
    let pat = ts.indices_of(0)[0];
    let position = if pmt_first { pat + 1 } else { pat + 2 };
    ts.units.insert(position, other);
    ts
}

fn changed_after_the_first(ts: &mut Ts) {
    let pmt_pid = ts.pmt_pid();
    let program = ts.program_number();
    let mut streams = ts.streams();
    streams.push((0x81, 0x400));
    let later: Vec<usize> = ts.indices_of(pmt_pid).into_iter().skip(1).collect();
    assert!(later.len() >= 2, "the fixture repeats its PMT");
    for index in later {
        let counter = ts.packet(index)[3] & 0xF;
        ts.units[index] = ts.pmt_unit(pmt_pid, program, counter, &streams);
    }
}

fn with_parity(ts: &Ts, parity: u8) -> Vec<u8> {
    ts.units
        .iter()
        .flat_map(|unit| unit.iter().copied().chain(std::iter::repeat_n(parity, 16)))
        .collect()
}

fn same_packets(read: &Read, clean: &Read) {
    assert_eq!(read.packets.len(), clean.packets.len());
    for (a, b) in read.packets.iter().zip(&clean.packets) {
        assert_eq!((a.stream, &a.data, a.pts), (b.stream, &b.data, b.pts));
    }
}

#[test]
fn the_first_program_is_read_and_the_streams_of_the_others_are_listed_after_it() {
    for pmt_first in [false, true] {
        let ts = two_programs(pmt_first);
        let read = read_bytes(&ts.bytes(), "multiplex.ts").unwrap();
        let clean = clean();
        assert_eq!(read.info.streams.len(), clean.info.streams.len() + 3);
        for index in 0..clean.info.streams.len() {
            assert_eq!(
                read.info.streams[index].codec,
                clean.info.streams[index].codec
            );
        }
        let others: Vec<_> = read.info.streams[clean.info.streams.len()..]
            .iter()
            .map(|stream| (stream.kind(), stream.codec.clone()))
            .collect();
        assert_eq!(
            others,
            [
                (StreamKind::Video, Codec::Other("H.264".to_string())),
                (StreamKind::Audio, Codec::Other("AC-3".to_string())),
                (StreamKind::Audio, Codec::Other("MPEG audio".to_string())),
            ]
        );
        same_packets(&read, &clean);
        assert_eq!(read.damage.total(), 0);
    }
}

#[test]
fn a_multi_program_stream_converts_and_the_other_programs_are_reported_as_left_out() {
    let ts = two_programs(false);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("multiplex.ts");
    std::fs::write(&path, ts.bytes()).unwrap();
    let report = remux(&path, Container::Mp4).result.unwrap();
    assert_eq!(
        report.copied_streams,
        [StreamKind::Video, StreamKind::Audio]
    );
    assert_eq!((report.dropped.video, report.dropped.audio), (1, 2));
    assert!(report
        .notes
        .iter()
        .any(|note| matches!(note, VideoNote::StreamsDropped { .. })));
}

#[test]
fn a_program_announced_but_never_described_does_not_stop_the_conversion() {
    let mut ts = base();
    let chosen = (ts.program_number(), ts.pmt_pid());
    ts.set_programs(&[chosen, (chosen.0 + 1, OTHER_PMT)]);
    let read = read_bytes(&ts.bytes(), "silent.ts").unwrap();
    same_packets(&read, &clean());
}

#[test]
fn many_programs_stay_within_the_stream_limit_and_the_first_still_converts() {
    let mut ts = base();
    let chosen = (ts.program_number(), ts.pmt_pid());
    let mut programs = vec![chosen];
    let pat = ts.indices_of(0)[0];
    for number in 1..=40_u16 {
        let pmt = 0x1200 + number;
        programs.push((chosen.0 + number, pmt));
        let unit = ts.pmt_unit(pmt, chosen.0 + number, 0, &OTHER_STREAMS);
        ts.units.insert(pat + 1, unit);
    }
    ts.set_programs(&programs);
    let read = read_bytes(&ts.bytes(), "wide.ts").unwrap();
    assert_eq!(read.info.streams.len(), VideoLimits::default().max_streams);
    same_packets(&read, &clean());
}

#[test]
fn a_program_map_that_changes_after_the_first_is_counted_once_as_damage() {
    let mut ts = base();
    changed_after_the_first(&mut ts);
    let read = read_bytes(&ts.bytes(), "pmt-change.ts").unwrap();
    assert_eq!(read.damage.table_changes, 1, "{:?}", read.damage);
    assert_eq!(read.damage.total(), 1, "{:?}", read.damage);
    same_packets(&read, &clean());
}

#[test]
fn a_program_map_change_is_reported_by_the_damage_note_and_refused_by_fail_on_loss() {
    let mut ts = base();
    changed_after_the_first(&mut ts);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pmt-change.ts");
    std::fs::write(&path, ts.bytes()).unwrap();
    let report = remux(&path, Container::Mkv).result.unwrap();
    let note = report
        .notes
        .iter()
        .find(|note| matches!(note, VideoNote::StreamDamage { .. }))
        .expect("a damage note");
    assert!(note
        .sentence()
        .contains("1 program map change after the first"));
}

#[test]
fn an_unchanged_program_map_repeated_is_not_damage() {
    let read = clean();
    assert_eq!(read.damage.table_changes, 0);
}

#[test]
fn packets_of_204_bytes_read_like_packets_of_188() {
    let ts = base();
    let clean = clean();
    for parity in [0x00, 0xAA, 0x47] {
        let read = read_bytes(&with_parity(&ts, parity), "dvb-asi.ts").unwrap();
        assert_eq!(read.info.container, "mpeg-ts");
        assert_eq!(read.damage.total(), 0, "{:?}", read.damage);
        assert_eq!(read.info.duration_micros, clean.info.duration_micros);
        same_packets(&read, &clean);
    }
}

#[test]
fn a_204_byte_stream_converts_into_mp4_and_mkv() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dvb-asi.ts");
    std::fs::write(&path, with_parity(&base(), 0x55)).unwrap();
    for target in [Container::Mp4, Container::Mkv] {
        let report = remux(&path, target).result.unwrap();
        assert_eq!(
            report.copied_streams,
            [StreamKind::Video, StreamKind::Audio]
        );
    }
}

#[test]
fn a_204_byte_stream_that_loses_sync_is_resynchronised_and_counted() {
    let mut bytes = with_parity(&base(), 0x00);
    let at = 204 * (bytes.len() / 204 / 2);
    bytes.splice(at..at, std::iter::repeat_n(0xAA, 77));
    let read = read_bytes(&bytes, "dvb-asi-garbage.ts").unwrap();
    assert!(read.damage.bad_packets >= 1, "{:?}", read.damage);
    assert!(read.packets.len() > 100);
}

fn seeds() -> Vec<(&'static str, Vec<u8>)> {
    let mut changed = base();
    changed_after_the_first(&mut changed);
    let mut silent = base();
    let chosen = (silent.program_number(), silent.pmt_pid());
    let mut programs = vec![chosen];
    programs.extend((1..=40_u16).map(|number| (chosen.0 + number, 0x1200 + number)));
    silent.set_programs(&programs);
    vec![
        ("multi_program", two_programs(false).bytes()),
        ("pmt_change_mid_file", changed.bytes()),
        ("packets_of_204_bytes", with_parity(&base(), 0xAA)),
        ("hostile_pat_lists_programs_without_pmts", silent.bytes()),
    ]
}

fn corpus(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus/ts_remux")
        .join(name)
}

#[test]
fn the_committed_program_seeds_are_what_the_builders_make() {
    for (name, bytes) in seeds() {
        let committed = std::fs::read(corpus(name)).unwrap();
        assert!(committed == bytes, "{name} is out of date");
    }
}

#[test]
#[ignore = "development only: rewrites the committed transport stream fuzz seeds"]
fn rewrite_the_committed_program_seeds() {
    for (name, bytes) in seeds() {
        std::fs::write(corpus(name), bytes).unwrap();
    }
}
