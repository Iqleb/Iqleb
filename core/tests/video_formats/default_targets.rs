use iqleb_core::{convert, default_output_format, ConvertOptions, InputFormat, OutputFormat};

use super::support::fixture;

#[test]
fn webm_and_3gpp_files_convert_with_their_default_target() {
    let dir = tempfile::tempdir().unwrap();
    for (name, as_name) in [
        ("webm-av1-vorbis-hdr.webm", "a.webm"),
        ("webm-vp8-vorbis-live.webm", "b.webm"),
        ("webm-vp8-vorbis.webm", "c.webm"),
        ("phone-h263-amr-text.3gp", "d.3gp"),
        ("phone-h263-amr.3gp", "e.3gp"),
        ("phone-h263-amr.3gp", "f.3g2"),
        ("phone-mpeg4-aac.3g2", "g.3g2"),
    ] {
        let input = dir.path().join(as_name);
        std::fs::copy(fixture(name), &input).unwrap();
        let options = ConvertOptions {
            to: default_output_format(InputFormat::from_path(&input).unwrap()),
            ..ConvertOptions::default()
        };
        let output = input.with_extension(options.to.extension());
        let report = convert(&input, &output, &options, |_| {});
        assert!(report.is_ok(), "{name} as {as_name}: {report:?}");
    }
}

#[test]
fn every_video_container_has_its_default_target() {
    for (inputs, target) in [
        (
            &[
                InputFormat::Mp4,
                InputFormat::Mov,
                InputFormat::M4v,
                InputFormat::Webm,
            ][..],
            OutputFormat::Mkv,
        ),
        (
            &[
                InputFormat::Mkv,
                InputFormat::Mpegts,
                InputFormat::Mpegps,
                InputFormat::ThreeGp,
                InputFormat::ThreeG2,
            ],
            OutputFormat::Mp4,
        ),
    ] {
        for input in inputs {
            assert_eq!(default_output_format(*input), target, "{input:?}");
        }
    }
}
