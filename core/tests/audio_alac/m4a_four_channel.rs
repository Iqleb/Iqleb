use crate::audio_formats::support::{run, signal, Depth};
use crate::audio_formats::wav_container::{mask_and_data, masked_wav};
use iqleb_core::OutputFormat;

#[test]
fn a_quad_source_is_refused_by_name_instead_of_labelled_with_a_centre() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 4, 2_000);
    let source = masked_wav(dir.path(), 4, Depth::S16, 0x33, &data);
    let error = run(&source, &dir.path().join("quad.m4a"), OutputFormat::M4a).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("quad") && text.contains("ALAC"), "{text}");
}

#[test]
fn a_centre_four_source_keeps_its_four_point_zero_label_through_alac() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 4, 2_000);
    let source = masked_wav(dir.path(), 4, Depth::S16, 0x107, &data);
    let m4a = dir.path().join("centre.m4a");
    let back = dir.path().join("back.wav");
    run(&source, &m4a, OutputFormat::M4a).unwrap();
    run(&m4a, &back, OutputFormat::Wav).unwrap();
    assert_eq!(mask_and_data(&back), (0x107, data));
}
