use iqleb_core::video::{planned_output_bytes, VideoLimits};

use super::support::*;

fn run(limits: VideoLimits) -> Run<'static> {
    Run {
        limits,
        ..Run::default()
    }
}

fn path(converted: &Converted) -> String {
    converted.dir.path().join("in.tv").display().to_string()
}

#[test]
fn a_declared_duration_equal_to_the_limit_converts_and_one_more_is_refused() {
    let limits = VideoLimits {
        max_duration_seconds: 60,
        ..VideoLimits::default()
    };
    let mut info = standard_info();
    info.duration_micros = Some(60_000_000);
    convert(&info, &standard_packets(6, false), &run(limits))
        .result
        .unwrap();

    info.duration_micros = Some(60_000_001);
    let converted = convert(&info, &standard_packets(6, false), &run(limits));
    assert_eq!(refusal_kind(&converted.result), "video-duration-limit");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' runs 1 min 1 s, longer than the 1 min 0 s Iqleb converts in one file. Convert a shorter recording instead.",
            path(&converted)
        )
    );
    assert!(!converted.output.exists());
}

#[test]
fn a_header_that_omits_its_duration_is_stopped_while_the_packets_are_read() {
    let limits = VideoLimits {
        max_duration_seconds: 1,
        ..VideoLimits::default()
    };
    let packets = standard_packets(90, false);
    let converted = convert(&standard_info(), &packets, &run(limits));

    assert_eq!(refusal_kind(&converted.result), "video-duration-limit");
    assert!(converted.muxer.written.len() < packets.len());
    assert!(!converted.output.exists());
}

#[test]
fn a_header_that_understates_its_duration_is_stopped_while_the_packets_are_read() {
    let limits = VideoLimits {
        max_duration_seconds: 1,
        ..VideoLimits::default()
    };
    let mut info = standard_info();
    info.duration_micros = Some(500_000);
    let converted = convert(&info, &standard_packets(90, false), &run(limits));

    assert_eq!(refusal_kind(&converted.result), "video-duration-limit");
}

#[test]
fn resolution_at_the_limit_converts_and_one_more_pixel_is_refused() {
    let limits = VideoLimits {
        max_width: 1920,
        max_height: 1080,
        ..VideoLimits::default()
    };
    convert(&standard_info(), &standard_packets(6, false), &run(limits))
        .result
        .unwrap();

    let narrower = VideoLimits {
        max_width: 1919,
        ..limits
    };
    let converted = convert(
        &standard_info(),
        &standard_packets(6, false),
        &run(narrower),
    );
    assert_eq!(refusal_kind(&converted.result), "video-resolution-limit");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' is 1920 by 1080 pixels, larger than the 1919 by 1080 Iqleb converts.",
            path(&converted)
        )
    );

    let shorter = VideoLimits {
        max_height: 1079,
        ..limits
    };
    let converted = convert(&standard_info(), &standard_packets(6, false), &run(shorter));
    assert_eq!(refusal_kind(&converted.result), "video-resolution-limit");
}

#[test]
fn a_packet_count_at_the_limit_converts_and_one_more_is_refused_while_reading() {
    let packets = standard_packets(12, false);
    let at = VideoLimits {
        max_packets: packets.len() as u64,
        ..VideoLimits::default()
    };
    convert(&standard_info(), &packets, &run(at))
        .result
        .unwrap();

    let below = VideoLimits {
        max_packets: packets.len() as u64 - 1,
        ..VideoLimits::default()
    };
    let converted = convert(&standard_info(), &packets, &run(below));
    assert_eq!(refusal_kind(&converted.result), "video-packet-limit");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' holds more than {} packets, the most Iqleb converts in one file. Convert a shorter recording instead.",
            path(&converted),
            packets.len() - 1
        )
    );
    assert!(!converted.output.exists());
}

#[test]
fn a_declared_packet_count_over_the_limit_is_refused_before_any_packet_is_read() {
    let limits = VideoLimits {
        max_packets: 100,
        ..VideoLimits::default()
    };
    let mut info = standard_info();
    info.declared_packets = Some(101);
    let packets = standard_packets(6, false);
    let converted = convert(&info, &packets, &run(limits));
    assert_eq!(refusal_kind(&converted.result), "video-packet-limit");

    let mut info = standard_info();
    info.streams[1].declared_packets = Some(101);
    let converted = convert(&info, &packets, &run(limits));
    assert_eq!(refusal_kind(&converted.result), "video-packet-limit");

    info.streams[1].declared_packets = Some(100);
    convert(&info, &packets, &run(limits)).result.unwrap();
}

#[test]
fn a_packet_at_the_size_limit_converts_and_one_more_byte_is_refused() {
    let mut packets = standard_packets(6, false);
    packets[0].data = vec![7; 4096];
    let at = VideoLimits {
        max_packet_bytes: 4096,
        ..VideoLimits::default()
    };
    convert(&standard_info(), &packets, &run(at))
        .result
        .unwrap();

    packets[0].data = vec![7; 4097];
    let converted = convert(&standard_info(), &packets, &run(at));
    assert_eq!(refusal_kind(&converted.result), "video-packet-size-limit");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' holds a packet of 4.0 KiB, above the 4.0 KiB limit.",
            path(&converted)
        )
    );
}

#[test]
fn declared_element_counts_and_depth_are_refused_up_front() {
    let limits = VideoLimits {
        max_elements: 1000,
        max_nesting_depth: 8,
        ..VideoLimits::default()
    };
    let mut info = standard_info();
    info.elements = 1000;
    info.nesting_depth = 8;
    convert(&info, &standard_packets(6, false), &run(limits))
        .result
        .unwrap();

    info.elements = 1001;
    let converted = convert(&info, &standard_packets(6, false), &run(limits));
    assert_eq!(refusal_kind(&converted.result), "video-element-limit");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' holds more than 1,000 container elements, the most Iqleb converts.",
            path(&converted)
        )
    );

    info.elements = 0;
    info.nesting_depth = 9;
    let converted = convert(&info, &standard_packets(6, false), &run(limits));
    assert_eq!(refusal_kind(&converted.result), "video-nesting-limit");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' nests its container elements more than 8 levels deep, the most Iqleb converts.",
            path(&converted)
        )
    );
}

#[test]
fn a_header_that_understates_its_structure_is_stopped_by_the_guard_while_reading() {
    let limits = VideoLimits {
        max_elements: 50,
        max_nesting_depth: 4,
        ..VideoLimits::default()
    };
    let packets = standard_packets(6, false);

    for (at, over, kind) in [
        (
            elements_trailer(50),
            elements_trailer(51),
            "video-element-limit",
        ),
        (depth_trailer(4), depth_trailer(5), "video-nesting-limit"),
    ] {
        let read = |trailer: &[u8]| {
            convert_with(
                &standard_info(),
                &packets,
                trailer,
                &run(limits),
                TestMuxer::new(),
            )
        };
        read(&at)
            .result
            .unwrap_or_else(|error| panic!("{kind}: {error}"));
        let over = read(&over);
        assert_eq!(refusal_kind(&over.result), kind);
        assert!(!over.output.exists(), "{kind}");
    }
}

#[test]
fn a_planned_output_above_the_limit_is_refused_before_anything_is_staged() {
    let packets = standard_packets(6, false);
    let probe = convert(&standard_info(), &packets, &Run::default());
    let input_bytes = std::fs::metadata(probe.dir.path().join("in.tv"))
        .unwrap()
        .len();
    let planned = planned_output_bytes(input_bytes);

    let at = VideoLimits {
        max_output_bytes: planned,
        ..VideoLimits::default()
    };
    convert(&standard_info(), &packets, &run(at))
        .result
        .unwrap();

    let below = VideoLimits {
        max_output_bytes: planned - 1,
        ..VideoLimits::default()
    };
    let converted = convert(&standard_info(), &packets, &run(below));
    assert_eq!(refusal_kind(&converted.result), "video-output-limit");
    assert!(refusal_text(&converted.result).starts_with(&format!(
        "Converting '{}' would write about 1.0 MiB, above the 1.0 MiB one output may hold.",
        path(&converted)
    )));
    assert!(converted.muxer.begun.is_none());
}
