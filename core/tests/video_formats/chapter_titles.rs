use iqleb_core::video::{
    convert_video, muxer_for, open_demuxer, Chapter, CodecError, Container, ContainerInfo, Demuxer,
    Packet, UnknownDiskSpace, VideoLimits, VideoOptions, VideoRequest,
};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::*;

struct Retitled<D> {
    inner: D,
    info: ContainerInfo,
}

impl<D: Demuxer> Demuxer for Retitled<D> {
    fn info(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError> {
        self.inner.next_packet()
    }

    fn working_set_bytes(&self) -> usize {
        self.inner.working_set_bytes()
    }
}

fn titles_in_mp4(titles: &[String]) -> Vec<Option<String>> {
    let input = fixture("mkv-vp9-opus-chapters.mkv");
    let limits = VideoLimits::default();
    let inner = open_demuxer(&input, &limits).unwrap();
    let mut info = inner.info().clone();
    info.chapters = titles
        .iter()
        .enumerate()
        .map(|(index, title)| Chapter {
            start_micros: index as u64 * 1_000,
            end_micros: index as u64 * 1_000 + 1_000,
            title: Some(title.clone()),
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.mp4");
    let request = VideoRequest {
        input: &input,
        output: &output,
        options: &VideoOptions::default(),
        limits: &limits,
        on_existing: OnExisting::Replace,
        cancellation: &ConversionCancellation::new(),
        disk: &UnknownDiskSpace,
    };
    let mut muxer = muxer_for(Container::Mp4).unwrap();
    convert_video(&request, &mut Retitled { inner, info }, &mut muxer, |_| {}).unwrap();
    let (written, _) = read_all(&output, &limits).unwrap();
    written
        .chapters
        .into_iter()
        .map(|chapter| chapter.title)
        .collect()
}

#[test]
fn a_long_title_is_cut_between_two_characters() {
    let titles = [
        format!("{}é tail", "a".repeat(254)),
        format!("{}🎬 tail", "a".repeat(252)),
        format!("{}é tail", "a".repeat(253)),
        "b".repeat(300),
        "é".repeat(20),
    ];
    assert_eq!(
        titles_in_mp4(&titles),
        [
            Some("a".repeat(254)),
            Some("a".repeat(252)),
            Some(format!("{}é", "a".repeat(253))),
            Some("b".repeat(255)),
            Some("é".repeat(20)),
        ]
    );
}
