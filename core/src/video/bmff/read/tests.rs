use std::io::Write;

use super::super::super::limits::{StructureGuard, VideoLimits};
use super::super::super::pipeline::Demuxer;
use super::super::boxes::{listed, put, put_full, STEPS};
use super::super::metadata::FIELD_COPIES;
use super::{
    expand, frame_rate, stbl, BmffDemuxer, CodecError, FrameRate, StructureLimit, Trak, RUN_BYTES,
    SAMPLE_BYTES,
};
use crate::video::error::{Refusal, VideoError};
use crate::video::position_captions::set_aside;
use crate::video::stream::Codec;
use crate::ConversionCancellation;

fn words(out: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        out.extend_from_slice(&value.to_be_bytes());
    }
}

fn table(out: &mut Vec<u8>, kind: &[u8; 4], values: &[u32]) {
    put_full(out, kind, 0, 0, |out| words(out, values));
}

fn trak(out: &mut Vec<u8>, id: u32, offset: u32) {
    put(out, b"trak", |out| {
        let mut header = [0; 18];
        header[2] = id;
        table(out, b"tkhd", &header);
        put(out, b"mdia", |out| {
            table(out, b"mdhd", &[0, 0, 1000, 0, 0]);
            put(out, b"minf", |out| {
                put(out, b"stbl", |out| {
                    table(out, b"stts", &[1, 1, 10]);
                    table(out, b"stsc", &[1, 1, 1, 1]);
                    table(out, b"stsz", &[1, 1]);
                    table(out, b"stco", &[1, offset]);
                });
            });
        });
    });
}

fn data(out: &mut Vec<u8>) {
    put(out, b"data", |out| {
        words(out, &[1, 0]);
        out.push(b'v');
    });
}

fn fragment(out: &mut Vec<u8>, id: u32) {
    put(out, b"moof", |out| {
        put(out, b"traf", |out| {
            put_full(out, b"tfhd", 0, 0x2_0000, |out| words(out, &[id]));
            table(out, b"trun", &[2]);
        });
    });
}

struct Movie<'a> {
    tracks: &'a [(u32, u32)],
    defaults: &'a [(u32, u32)],
    fragments: &'a [u32],
    udta: &'a dyn Fn(&mut Vec<u8>),
}

impl Movie<'_> {
    fn moov(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, b"moov", |out| {
            for &(id, offset) in self.tracks {
                trak(out, id, offset);
            }
            put(out, b"mvex", |out| {
                for &(id, duration) in self.defaults {
                    table(out, b"trex", &[id, 1, duration, 1, 0]);
                }
            });
            put(out, b"udta", |out| (self.udta)(out));
        });
        out
    }

    fn file(&self) -> tempfile::NamedTempFile {
        let mut bytes = Vec::new();
        put(&mut bytes, b"mdat", |out| {
            out.resize(out.len() + self.tracks.len(), 0)
        });
        bytes.extend(self.moov());
        for &id in self.fragments {
            fragment(&mut bytes, id);
        }
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&bytes).unwrap();
        file
    }

    fn open(&self, limits: &VideoLimits) -> Result<BmffDemuxer, String> {
        BmffDemuxer::open(self.file().path(), limits).map_err(|error| format!("{error:?}"))
    }
}

fn packets(demuxer: &mut BmffDemuxer) -> Vec<(usize, u64)> {
    std::iter::from_fn(|| demuxer.next_packet().unwrap())
        .map(|packet| (packet.stream, packet.duration))
        .collect()
}

fn named_fields(out: &mut Vec<u8>, count: u32) {
    put_full(out, b"meta", 0, 0, |out| {
        put(out, b"ilst", |out| {
            for index in 0..count {
                put(out, b"----", |out| {
                    put_full(out, b"name", 0, 0, |out| {
                        out.extend_from_slice(format!("field {index}").as_bytes());
                    });
                    data(out);
                });
            }
        });
    });
}

fn reading_steps(count: u32) -> u64 {
    let tracks: Vec<(u32, u32)> = (0..count).map(|i| (i + 1, 8 + i)).collect();
    let defaults: Vec<(u32, u32)> = (0..count).map(|i| (i + 1, 20)).collect();
    let fragments = vec![count; count as usize];
    let movie = Movie {
        tracks: &tracks,
        defaults: &defaults,
        fragments: &fragments,
        udta: &|out| named_fields(out, count),
    };
    STEPS.with(|steps| steps.set(0));
    let mut demuxer = movie.open(&VideoLimits::default()).unwrap();
    assert_eq!(demuxer.info().metadata.len(), count as usize);
    assert_eq!(packets(&mut demuxer).len(), 3 * count as usize);
    STEPS.with(std::cell::Cell::get)
}

#[test]
fn reading_work_grows_with_the_file() {
    let small = reading_steps(64);
    let large = reading_steps(512);
    assert!(small > 0);
    assert!(large <= 8 * small + 64, "{small} then {large}");
}

fn keyed_fields(out: &mut Vec<u8>) {
    put_full(out, b"meta", 0, 0, |out| {
        put_full(out, b"keys", 0, 0, |out| {
            words(out, &[1, 8 + 100]);
            out.extend_from_slice(b"mdta");
            out.extend_from_slice(&[b'k'; 100]);
        });
        put(out, b"ilst", |out| {
            for _ in 0..3 {
                put(out, &1_u32.to_be_bytes(), data);
            }
        });
    });
}

#[test]
fn metadata_is_read_within_the_working_memory() {
    let movie = Movie {
        tracks: &[],
        defaults: &[],
        fragments: &[],
        udta: &keyed_fields,
    };
    let field = FIELD_COPIES * (std::mem::size_of::<(String, String)>() + 100 + 1);
    let needed = movie.moov().len() - 8 + 3 * field;
    let limits = |bytes| VideoLimits {
        memory_bytes: Some(bytes),
        ..VideoLimits::default()
    };
    let demuxer = movie.open(&limits(needed)).unwrap();
    assert_eq!(demuxer.working_set_bytes(), needed);
    let refusal = movie.open(&limits(needed - 1)).err().unwrap();
    assert!(refusal.contains("Memory"), "{refusal}");
}

#[test]
fn packets_keep_their_order_and_a_shared_id_keeps_the_first_entry() {
    let movie = Movie {
        tracks: &[(7, 9), (7, 9), (3, 8)],
        defaults: &[(7, 20), (7, 30), (3, 40)],
        fragments: &[7, 3, 5],
        udta: &|_| {},
    };
    let mut demuxer = movie.open(&VideoLimits::default()).unwrap();
    assert_eq!(
        packets(&mut demuxer),
        [
            (2, 10),
            (0, 10),
            (1, 10),
            (0, 20),
            (0, 20),
            (2, 40),
            (2, 40)
        ]
    );
    assert_eq!(demuxer.working_set_bytes(), movie.moov().len() - 8);
}

#[test]
fn packet_selection_work_grows_with_the_packet_count() {
    let selection_steps = |count: u32| {
        let tracks: Vec<(u32, u32)> = (0..count).map(|i| (i + 1, 8 + i)).collect();
        let movie = Movie {
            tracks: &tracks,
            defaults: &[],
            fragments: &[],
            udta: &|_| {},
        };
        let mut demuxer = movie.open(&VideoLimits::default()).unwrap();
        STEPS.with(|steps| steps.set(0));
        let order: Vec<usize> = packets(&mut demuxer).iter().map(|p| p.0).collect();
        assert_eq!(order, (0..count as usize).collect::<Vec<_>>());
        STEPS.with(std::cell::Cell::get)
    };
    let (small, large) = (selection_steps(50), selection_steps(200));
    assert!(small > 0);
    assert!(large <= small * 8, "{small} then {large}");
}

fn sample_room(count: u32) -> usize {
    let samples = Trak {
        sample_count: u64::from(count),
        stts: vec![(count, 1)],
        stsc: vec![(1, count)],
        chunks: vec![0],
        constant_size: Some((0, count)),
        ..Trak::default()
    };
    expand(&samples, 0, usize::MAX).unwrap().0.capacity()
}

#[test]
fn a_list_reserves_what_it_was_charged_for() {
    for count in [1, 1000, 8 * 1000] {
        assert_eq!(sample_room(count), count as usize);
    }
}

#[test]
fn a_list_that_does_not_fit_is_refused_with_the_memory_limit() {
    let refused = listed((0..usize::MAX).map(|_| 0_u64), &mut 8);
    assert!(matches!(
        refused,
        Err(CodecError::Limit(StructureLimit::Memory {
            bytes: usize::MAX,
            budget: 8
        }))
    ));
}

#[test]
fn a_count_that_does_not_fit_is_refused_with_the_memory_limit() {
    let samples = Trak {
        sample_count: u64::MAX,
        ..Trak::default()
    };
    let refused = expand(&samples, 0, usize::MAX);
    assert!(matches!(
        refused,
        Err(CodecError::Limit(StructureLimit::Memory { .. }))
    ));
}

#[test]
fn a_table_that_ends_early_is_refused_as_damaged() {
    let mut table = Vec::new();
    put_full(&mut table, b"stz2", 0, 0, |out| {
        words(out, &[4, 3]);
        out.push(0x11);
    });
    let refused = stbl(
        &table,
        &mut Trak {
            room: usize::MAX,
            ..Trak::default()
        },
        &VideoLimits::default(),
        &mut StructureGuard::new(&VideoLimits::default()),
    );
    assert!(matches!(refused, Err(CodecError::Damaged(_))));
}

#[test]
fn a_last_frame_of_another_length_keeps_the_frame_rate_constant() {
    let rate_of = |stts: &[(u32, u32)]| {
        frame_rate(&Trak {
            timescale: 30,
            stts: stts.to_vec(),
            ..Trak::default()
        })
    };
    for constant in [&[(5, 1)][..], &[(5, 1), (1, 2)], &[(0, 9), (5, 1)]] {
        let rate = rate_of(constant);
        assert!(matches!(rate, FrameRate::Constant { num: 30, den: 1 }));
    }
    for variable in [&[(5, 1), (2, 2)][..], &[(5, 1), (1, 2), (1, 3)]] {
        assert!(matches!(rate_of(variable), FrameRate::Variable { .. }));
    }
}

#[test]
fn an_average_frame_rate_that_does_not_fit_is_left_out() {
    let average_of = |timescale: u32, stts: &[(u32, u32)]| match frame_rate(&Trak {
        timescale,
        stts: stts.to_vec(),
        ..Trak::default()
    }) {
        FrameRate::Variable { average } => average,
        _ => panic!("the frame rate is variable"),
    };
    let most = u32::MAX;
    assert_eq!(average_of(30, &[(most, most); 3]), None);
    assert_eq!(average_of(most, &[(most, 1), (most, 2), (most, 3)]), None);
    assert_eq!(average_of(30, &[(5, 1), (2, 2)]), Some((70, 3)));
}

fn open_bytes(bytes: &[u8]) -> Result<BmffDemuxer, CodecError> {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(bytes).unwrap();
    BmffDemuxer::open(file.path(), &VideoLimits::default())
}

fn short_large_header(kind: &[u8; 4], extra: usize) -> Vec<u8> {
    let mut out = Vec::new();
    words(&mut out, &[1]);
    out.extend_from_slice(kind);
    out.resize(out.len() + extra, 0);
    out
}

#[test]
fn a_large_box_header_cut_by_the_end_of_the_file_is_a_damaged_box() {
    let movie = Movie {
        tracks: &[(1, 8)],
        defaults: &[],
        fragments: &[],
        udta: &|_| {},
    };
    let complete = std::fs::read(movie.file().path()).unwrap();
    let expected = packets(&mut open_bytes(&complete).unwrap());
    assert_eq!(expected.len(), 1);
    for extra in [0, 4, 7] {
        let trailing = [complete.clone(), short_large_header(b"free", extra)].concat();
        assert_eq!(packets(&mut open_bytes(&trailing).unwrap()), expected);
        let fragment = [complete.clone(), short_large_header(b"moof", extra)].concat();
        for refused in [short_large_header(b"free", extra), fragment] {
            assert!(matches!(
                open_bytes(&refused),
                Err(CodecError::Damaged(detail))
                    if detail.contains("a top-level box runs past the end of the file")
            ));
        }
    }
}

fn length_header(out: &mut Vec<u8>, kind: &[u8; 4], version: u8, duration: u64) {
    put_full(out, kind, version, 0, |out| {
        let long = version == 1;
        out.resize(out.len() + if long { 16 } else { 8 }, 0);
        words(out, &[1000]);
        if long {
            out.extend_from_slice(&duration.to_be_bytes());
        } else {
            words(out, &[u32::try_from(duration).unwrap()]);
        }
        words(out, &[0]);
    });
}

fn duration_read(version: u8, movie: u64, track: u64) -> Option<u64> {
    let mut bytes = Vec::new();
    put(&mut bytes, b"moov", |out| {
        length_header(out, b"mvhd", version, movie);
        put(out, b"trak", |out| {
            put(out, b"mdia", |out| {
                length_header(out, b"mdhd", version, track)
            });
        });
    });
    open_bytes(&bytes).unwrap().info().duration_micros
}

#[test]
fn a_duration_marked_as_unknown_is_not_a_length() {
    for (version, unknown) in [(0, u64::from(u32::MAX)), (1, u64::MAX)] {
        assert_eq!(duration_read(version, 3000, unknown), Some(3_000_000));
        assert_eq!(duration_read(version, unknown, 2000), Some(2_000_000));
        assert_eq!(duration_read(version, unknown, unknown), None);
    }
    let longest = u64::from(u32::MAX) - 1;
    assert_eq!(duration_read(0, longest, 2000), Some(longest * 1000));
    let wide = u64::from(u32::MAX);
    assert_eq!(duration_read(1, wide, 2000), Some(wide * 1000));
}

fn caption_scan_steps(count: u32) -> u64 {
    let tracks: Vec<(u32, u32)> = (0..count).map(|i| (i + 1, 8 + i)).collect();
    let defaults: Vec<(u32, u32)> = (0..count).map(|i| (i + 1, 20)).collect();
    let fragments: Vec<u32> = (1..=count).collect();
    let movie = Movie {
        tracks: &tracks,
        defaults: &defaults,
        fragments: &fragments,
        udta: &|_| {},
    };
    let file = movie.file();
    let limits = VideoLimits::default();
    let mut info = BmffDemuxer::open(file.path(), &limits)
        .unwrap()
        .info()
        .clone();
    for stream in info.streams.iter_mut().step_by(2) {
        stream.codec = Codec::TimedText;
    }
    STEPS.with(|steps| steps.set(0));
    set_aside(
        file.path(),
        &mut info,
        &limits,
        &ConversionCancellation::new(),
    )
    .unwrap();
    STEPS.with(std::cell::Cell::get)
}

#[test]
fn the_caption_scan_grows_with_the_file() {
    let (small, large) = (caption_scan_steps(40), caption_scan_steps(320));
    assert!(small > 0);
    assert!(large <= small * 9, "{small} then {large}");
}

#[test]
fn a_skipped_stream_gives_no_packets() {
    let movie = Movie {
        tracks: &[(1, 8), (2, 9)],
        defaults: &[(1, 20), (2, 30)],
        fragments: &[1, 2],
        udta: &|_| {},
    };
    let mut demuxer = movie.open(&VideoLimits::default()).unwrap();
    let held = demuxer.working_set_bytes();
    demuxer.skip(0);
    assert!(demuxer.working_set_bytes() < held);
    assert!(demuxer.holds_packet());
    assert_eq!(packets(&mut demuxer), [(1, 10), (1, 30), (1, 30)]);
    assert!(!demuxer.holds_packet());
    assert_eq!(demuxer.queued, 0);
}

#[test]
fn the_caption_scan_stops_at_the_packet_limit() {
    let movie = Movie {
        tracks: &[(1, 8)],
        defaults: &[(1, 20)],
        fragments: &[1, 1, 1],
        udta: &|_| {},
    };
    let file = movie.file();
    let scan = |max_packets: u64| {
        let limits = VideoLimits {
            max_packets,
            ..VideoLimits::default()
        };
        let mut info = BmffDemuxer::open(file.path(), &limits)
            .unwrap()
            .info()
            .clone();
        info.streams[0].codec = Codec::TimedText;
        set_aside(
            file.path(),
            &mut info,
            &limits,
            &ConversionCancellation::new(),
        )
    };
    assert!(scan(6).is_ok());
    assert!(matches!(
        scan(5),
        Err(VideoError::Refused(Refusal::Packets { limit: 5, .. }))
    ));
}

fn sized_table(count: u32) -> Vec<u8> {
    let mut table = Vec::new();
    put_full(&mut table, b"stz2", 0, 0, |out| {
        words(out, &[4, count]);
        out.resize(out.len() + count.div_ceil(2) as usize, 0x11);
    });
    table
}

fn read_sizes(count: u32, room: usize) -> Result<usize, CodecError> {
    let limits = VideoLimits::default();
    let mut trak = Trak {
        room,
        ..Trak::default()
    };
    stbl(
        &sized_table(count),
        &mut trak,
        &limits,
        &mut StructureGuard::new(&limits),
    )?;
    Ok(room - trak.room)
}

#[test]
fn tables_are_charged_at_n_and_8n() {
    let room = 1 << 20;
    assert_eq!(read_sizes(1000, room).unwrap(), 4000);
    assert_eq!(read_sizes(8000, room).unwrap(), 32_000);
    assert!(read_sizes(1000, 4000).is_ok());
    assert!(matches!(
        read_sizes(1000, 3999),
        Err(CodecError::Limit(StructureLimit::Memory { .. }))
    ));
}

#[test]
fn a_track_that_is_read_out_holds_nothing() {
    let movie = Movie {
        tracks: &[(1, 8), (2, 8)],
        defaults: &[(1, 20), (2, 20)],
        fragments: &[1, 2],
        udta: &|_| {},
    };
    let mut demuxer = movie.open(&VideoLimits::default()).unwrap();
    while demuxer.next_packet().unwrap().is_some() {}
    assert!(demuxer.lanes.iter().all(|lane| lane.capacity() == 0));
}

#[test]
fn a_fragment_is_charged() {
    let movie = Movie {
        tracks: &[(1, 8)],
        defaults: &[(1, 20)],
        fragments: &[1],
        udta: &|_| {},
    };
    let fits = |budget: usize| {
        let mut demuxer = movie.open(&VideoLimits::default()).unwrap();
        demuxer.budget = budget;
        demuxer.load_fragment()
    };
    let held = movie
        .open(&VideoLimits::default())
        .unwrap()
        .working_set_bytes();
    let mut header = Vec::new();
    fragment(&mut header, 1);
    let needed = held + header.len() + RUN_BYTES + 2 * 3 * (size_of::<usize>() + SAMPLE_BYTES);
    assert!(fits(needed).unwrap());
    assert!(matches!(
        fits(needed - 1),
        Err(CodecError::Limit(StructureLimit::Memory { .. }))
    ));
}
