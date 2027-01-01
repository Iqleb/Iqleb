use std::path::{Path, PathBuf};

use iqleb_core::video::{
    convert_video, muxer_for, open_demuxer, preview, CodecError, Container, ContainerInfo, Demuxer,
    Packet, PlanDescription, StreamKind, UnknownDiskSpace, VideoLimits, VideoOptions, VideoRequest,
};
use iqleb_core::{ConversionCancellation, OnExisting, OutputFormat};

use super::phone_location::converted;
use super::support::{fixture, read_all};

const PRIVATE: [(&str, &str); 4] = [
    ("com.apple.quicktime.location.ISO6709", "+37.3349-122.0090/"),
    ("com.apple.quicktime.make", "Apple"),
    ("com.apple.quicktime.model", "iPhone 15"),
    ("location", "+12.3456+065.4321/"),
];
const KEPT: [(&str, &str); 2] = [("title", "Holiday"), ("artist", "Iqleb")];

struct Tagged<D> {
    inner: D,
    info: ContainerInfo,
}

impl<D: Demuxer> Demuxer for Tagged<D> {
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

fn rewrite(input: &Path, output: &Path, demuxer: &mut impl Demuxer, container: Container) {
    let request = VideoRequest {
        input,
        output,
        options: &VideoOptions::default(),
        limits: &VideoLimits::default(),
        on_existing: OnExisting::Replace,
        cancellation: &ConversionCancellation::new(),
        disk: &UnknownDiskSpace,
    };
    let mut muxer = muxer_for(container).unwrap();
    convert_video(&request, demuxer, &mut muxer, |_| {}).unwrap();
}

fn phone_recording(dir: &Path, source: &str, container: Container) -> PathBuf {
    let input = fixture(source);
    let output = dir.join(format!("phone.{}", container.name()));
    let inner = open_demuxer(&input, &VideoLimits::default()).unwrap();
    let mut info = inner.info().clone();
    info.metadata = PRIVATE
        .iter()
        .chain(&KEPT)
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    let mut demuxer = Tagged { inner, info };
    rewrite(&input, &output, &mut demuxer, container);
    output
}

fn holds(path: &Path, value: &str) -> bool {
    std::fs::read(path)
        .unwrap()
        .windows(value.len())
        .any(|window| window == value.as_bytes())
}

#[test]
fn strip_metadata_keeps_location_and_camera_tags_out_of_every_video_output() {
    let dir = tempfile::tempdir().unwrap();
    for source in [
        Container::Mov,
        Container::Mkv,
        Container::Mp4,
        Container::ThreeGp,
    ] {
        let input = phone_recording(dir.path(), "mp4-h264-aac.mp4", source);
        for (_, value) in PRIVATE {
            assert!(holds(&input, value), "{source:?}: {value}");
        }
        for to in [
            OutputFormat::Mp4,
            OutputFormat::Mov,
            OutputFormat::M4v,
            OutputFormat::Mkv,
            OutputFormat::M4a,
        ] {
            if OutputFormat::from_extension(source.name()) == Some(to) {
                continue;
            }
            let (output, notes) = converted(&input, to, true, true).unwrap();
            for (name, value) in PRIVATE {
                assert!(!holds(&output, value), "{source:?} to {to:?}: {name}");
                assert!(!holds(&output, name), "{source:?} to {to:?}: {name}");
            }
            for (_, value) in KEPT {
                assert!(holds(&output, value), "{source:?} to {to:?}: {value}");
            }
            let copied = usize::from(to == OutputFormat::M4a);
            assert_eq!(notes.len(), copied, "{source:?} to {to:?}: {notes:?}");
        }
    }
}

#[test]
fn a_decoded_audio_track_neither_holds_nor_counts_the_stripped_tags() {
    let dir = tempfile::tempdir().unwrap();
    let input = phone_recording(dir.path(), "mov-mpeg4-alac.mov", Container::Mov);

    let (output, notes) = converted(&input, OutputFormat::Wav, true, true).unwrap();

    for (name, value) in PRIVATE {
        assert!(!holds(&output, value), "{name}");
    }
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("decoded and encoded again"), "{notes:?}");
    let (_, notes) = converted(&input, OutputFormat::Wav, false, false).unwrap();
    assert!(
        notes
            .iter()
            .any(|note| note.starts_with("4 metadata fields")),
        "{notes:?}"
    );
}

#[test]
fn the_plan_counts_only_the_tags_that_are_carried() {
    let dir = tempfile::tempdir().unwrap();
    let input = phone_recording(dir.path(), "mp4-h264-aac.mp4", Container::Mov);
    let count = |strip_metadata| {
        let options = VideoOptions {
            strip_metadata,
            ..VideoOptions::default()
        };
        let output = dir.path().join("plan.mkv");
        let planned =
            preview(&input, &output, Container::Mkv, &options, &UnknownDiskSpace).unwrap();
        match planned.description {
            PlanDescription::Remux { metadata, .. } => metadata,
            PlanDescription::Refuse(refusal) => panic!("{refusal:?}"),
        }
    };

    assert_eq!((count(true), count(false)), (2, 6));
}

#[test]
fn a_conversion_without_strip_metadata_carries_every_tag() {
    let dir = tempfile::tempdir().unwrap();
    for source in [Container::Mov, Container::ThreeGp] {
        let input = phone_recording(dir.path(), "mp4-h264-aac.mp4", source);

        let (output, _) = converted(&input, OutputFormat::Mp4, false, false).unwrap();

        let (info, _) = read_all(&output, &VideoLimits::default()).unwrap();
        for (name, value) in PRIVATE.iter().chain(&KEPT) {
            let field = (name.to_string(), value.to_string());
            assert!(
                info.metadata.contains(&field),
                "{source:?}, {name}: {:?}",
                info.metadata
            );
        }
    }
}

const POSITION: &str = "GPS(-122.0090,37.3349,15)";
const SPEECH: &str = "Look at that bridge!";

struct Captioned<D> {
    inner: D,
    captions: Vec<&'static str>,
}

impl<D: Demuxer> Demuxer for Captioned<D> {
    fn info(&self) -> &ContainerInfo {
        self.inner.info()
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError> {
        let mut packet = self.inner.next_packet()?;
        if let Some(packet) = &mut packet {
            if self.info().streams[packet.stream].kind() == StreamKind::Subtitle
                && !self.captions.is_empty()
            {
                let text = self.captions.remove(0);
                packet.data = (text.len() as u16).to_be_bytes().to_vec();
                packet.data.extend_from_slice(text.as_bytes());
            }
        }
        Ok(packet)
    }

    fn working_set_bytes(&self) -> usize {
        self.inner.working_set_bytes()
    }
}

fn captioned_recording(dir: &Path, captions: &[&'static str]) -> PathBuf {
    let input = fixture("phone-h263-amr-text.3gp");
    let output = dir.join("captioned.3gp");
    let mut demuxer = Captioned {
        inner: open_demuxer(&input, &VideoLimits::default()).unwrap(),
        captions: captions.to_vec(),
    };
    rewrite(&input, &output, &mut demuxer, Container::ThreeGp);
    output
}

fn caption_plan(input: &Path, strip_metadata: bool) -> (usize, usize) {
    let options = VideoOptions {
        strip_metadata,
        ..VideoOptions::default()
    };
    let output = input.with_extension("mp4");
    let planned = preview(input, &output, Container::Mp4, &options, &UnknownDiskSpace).unwrap();
    match planned.description {
        PlanDescription::Remux { kept, dropped, .. } => (kept.len(), dropped.subtitle),
        PlanDescription::Refuse(refusal) => panic!("{refusal:?}"),
    }
}

#[test]
fn strip_metadata_leaves_out_a_caption_track_that_holds_positions() {
    let dir = tempfile::tempdir().unwrap();
    let input = captioned_recording(dir.path(), &[SPEECH, POSITION]);
    assert!(holds(&input, POSITION));

    let (output, notes) = converted(&input, OutputFormat::Mp4, true, false).unwrap();

    assert!(!holds(&output, POSITION));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("Left out 1 subtitle stream")
            && notes[0].contains("holds recording positions is never copied"),
        "{notes:?}"
    );
    assert_eq!(caption_plan(&input, true), (2, 1));
}

#[test]
fn strip_metadata_keeps_an_ordinary_caption_track() {
    let dir = tempfile::tempdir().unwrap();
    let input = captioned_recording(dir.path(), &[SPEECH, SPEECH]);

    let (output, notes) = converted(&input, OutputFormat::Mp4, true, false).unwrap();

    assert!(holds(&output, SPEECH));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(caption_plan(&input, true), (3, 0));
}

#[test]
fn a_position_caption_is_copied_without_strip_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let input = captioned_recording(dir.path(), &[SPEECH, POSITION]);

    let (output, notes) = converted(&input, OutputFormat::Mp4, false, false).unwrap();

    assert!(holds(&output, POSITION));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(caption_plan(&input, false), (3, 0));
}
