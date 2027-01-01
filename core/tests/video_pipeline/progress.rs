use iqleb_core::video::{Codec, ContainerInfo, Packet, VideoProgress};

use super::support::*;

fn video_only(frames: u64, declared: Option<u64>) -> (ContainerInfo, Vec<Packet>) {
    let mut info = info(TEST_CONTAINER, vec![video_stream(Codec::H264)]);
    info.duration_micros = declared;
    (info, video_packets(0, frames, false))
}

fn reports(info: &ContainerInfo, packets: &[Packet]) -> Vec<VideoProgress> {
    let (_dir, input, output) = prepare(info, packets, &[]);
    let mut seen = Vec::new();
    Run::default()
        .execute_file(&input, &output, &mut TestMuxer::new(), |p| seen.push(p))
        .unwrap();
    seen
}

#[test]
fn progress_follows_presentation_time_from_zero_to_the_declared_duration() {
    let (info, packets) = video_only(120, Some(4_000_000));
    let seen = reports(&info, &packets);

    assert_eq!(seen[0].presented_micros, 0);
    assert_eq!(seen[0].total_micros, Some(4_000_000));
    let last = seen.last().unwrap();
    assert_eq!(last.presented_micros, 4_000_000);
    assert_eq!(last.fraction(), Some(1.0));
    assert!(seen
        .windows(2)
        .all(|pair| pair[0].presented_micros <= pair[1].presented_micros));
    assert!((50..=102).contains(&seen.len()), "{}", seen.len());
}

#[test]
fn progress_counts_reordered_frames_by_presentation_time_not_by_packet_count() {
    let (info, packets) = video_only(120, Some(4_000_000));
    let seen = reports(&info, &packets);
    let reordered = {
        let (info, _) = video_only(120, Some(4_000_000));
        reports(&info, &video_packets(0, 120, true))
    };

    assert_eq!(reordered.last().unwrap().presented_micros, 4_066_667);
    assert!(reordered
        .windows(2)
        .all(|pair| pair[0].presented_micros <= pair[1].presented_micros));
    assert_eq!(seen.first(), reordered.first());
}

#[test]
fn an_undeclared_duration_reports_once_a_second_with_no_fraction() {
    let (info, packets) = video_only(120, None);
    let seen = reports(&info, &packets);

    assert!(seen
        .iter()
        .all(|p| p.total_micros.is_none() && p.fraction().is_none()));
    assert_eq!(seen.len(), 6);
    assert_eq!(seen.last().unwrap().presented_micros, 4_000_000);
}

#[test]
fn the_final_report_is_made_after_the_commit() {
    let (info, packets) = video_only(12, Some(400_000));
    let (_dir, input, output) = prepare(&info, &packets, &[]);
    let mut at_last = None;
    Run::default()
        .execute_file(&input, &output, &mut TestMuxer::new(), |p| {
            at_last = Some((p, output.exists()));
        })
        .unwrap();

    let (progress, committed) = at_last.unwrap();
    assert_eq!(progress.presented_micros, 400_000);
    assert!(committed);
}
