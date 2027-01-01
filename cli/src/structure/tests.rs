use super::render;
use iqleb_core::{
    inspect, AudioInspection, AudioTag, ImageInspection, InputFormat, INPUT_EXTENSIONS,
};
use std::path::Path;

#[test]
fn every_format_discards_private_inspection_fields() {
    let dir = tempfile::tempdir().unwrap();
    let load = |name: &str, data: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, data).unwrap();
        inspect(&path, None).unwrap()
    };
    let fixture = |name: &str| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures")
            .join(name);
        inspect(&path, None).unwrap()
    };
    let mut info = load(
        "PrivatePath.csv",
        "PrivateHeader,PrivateNumber\nPrivateSample,93847561\n",
    );
    info.sheet_names = vec!["PrivateSheet".into()];
    info.inspected_sheet = Some("PrivateSelector".into());
    info.suggested_delimiter = Some("PrivateDelimiter".into());
    info.notes = vec!["PrivateWarning".into()];
    info.columns[0].arrow_type = "PrivateType".into();
    info.columns[0].stats.min = Some("PrivateMin".into());
    info.columns[0].stats.max = Some("PrivateMax".into());
    info.image = Some(ImageInspection {
        width: 3,
        height: 2,
        frames: 1,
        color_type: "PrivateColor".into(),
        transparent: Some(true),
    });
    info.audio = Some(AudioInspection {
        container: "PrivateContainer".into(),
        codec: "PrivateCodec".into(),
        lossy: false,
        duration_seconds: None,
        sample_rate: 8000,
        channels: 1,
        bit_depth: None,
        bitrate_bps: None,
        tag_count: 1,
        tags: vec![AudioTag {
            field: "PrivateField",
            value: "PrivateValue".into(),
        }],
        cover_bytes: None,
        cover_mime: Some("PrivateMime".into()),
    });
    let mut font = fixture("fonts/latin.ttf").font.unwrap();
    font.family = Some("PrivateFamily".into());
    font.style = Some("PrivateStyle".into());
    font.license = Some("PrivateLicense".into());
    for table in &mut font.tables {
        table.tag = "PrivateTag".into();
    }
    info.font = Some(font);
    let mut video = fixture("video/mkv-h264-two-aac-subtitle.mkv")
        .video
        .unwrap();
    video.container = "PrivateVideo".into();
    video.brand = Some("PrivateBrand".into());
    for stream in &mut video.streams {
        stream.codec = "PrivateStream".into();
        stream.language = Some("PrivateLanguage".into());
    }
    info.video = Some(video);
    let mut deck = fixture("pptx/powerpoint-shaped.pptx").presentation.unwrap();
    deck.fonts = vec!["PrivateFont".into()];
    deck.text_preview = "PrivateSlide".into();
    for object in &mut deck.unsupported {
        object.kind = "PrivateKind".into();
    }
    info.presentation = Some(deck);
    let mut pdf = fixture("pdf/rectangular-table.pdf").pdf.unwrap();
    pdf.text_preview = "PrivatePage".into();
    info.pdf = Some(pdf);
    info.document = load("Private.md", "# PrivateHeading\n\nPrivateParagraph").document;
    info.subtitle = load(
        "Private.srt",
        "1\n00:00:01,000 --> 00:00:02,000\nPrivateCaption\n\n",
    )
    .subtitle;
    info.subtitle.as_mut().unwrap().encoding = "PrivateEncoding".into();
    info.model = load(
        "Private.obj",
        "o PrivateObject\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
    )
    .model;
    info.model.as_mut().unwrap().material_library = Some("PrivateMaterial".into());
    info.archive = Some(iqleb_core::archive::ArchiveInspection {
        top_level: vec!["PrivateEntry".into()],
        top_level_entries: vec![iqleb_core::archive::TopLevelEntry {
            name: "PrivateDirectory".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let formats = INPUT_EXTENSIONS
        .iter()
        .map(|ext| InputFormat::from_extension(ext).unwrap())
        .chain([
            InputFormat::PlainText,
            InputFormat::HtmlTables,
            InputFormat::Gzip,
            InputFormat::Zstd,
            InputFormat::Xz,
            InputFormat::Bzip2,
        ]);
    for format in formats {
        info.format = format;
        info.family = format.family();
        let text = render(&info, None).unwrap();
        assert!(
            !text.contains("Private") && !text.contains("93847561"),
            "{text}"
        );
        assert!(render(&info, Some("PrivateProgram")).is_none());
    }
}
