use super::support::{converted, to, write};
use iqleb_core::audio::AudioOptions;
use iqleb_core::{
    allowed_outputs, ConvertOptions, CsvOptions, InputEncoding, InputFormat, OutputFormat,
};

fn silence_free_wav() -> Vec<u8> {
    let data: Vec<u8> = (0..800_i16)
        .flat_map(|sample| (sample * 40 - 16_000).to_le_bytes())
        .collect();
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(8_000_u32.to_le_bytes());
    wav.extend(16_000_u32.to_le_bytes());
    wav.extend(2_u16.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    wav
}

#[test]
fn au_caf_and_m4a_rewrite_as_m4a_without_changing_a_sample() {
    for (input, written_as) in [
        (InputFormat::Au, OutputFormat::Au),
        (InputFormat::Caf, OutputFormat::Caf),
        (InputFormat::M4a, OutputFormat::M4a),
    ] {
        assert!(allowed_outputs(input).contains(&OutputFormat::M4a));
        let dir = tempfile::tempdir().unwrap();
        let wav = write(dir.path(), "tone.wav", &silence_free_wav());
        let source = converted(&wav, &to(written_as), "source");
        let reencode = ConvertOptions {
            audio: AudioOptions {
                sample_rate: Some(8_000),
                ..Default::default()
            },
            ..to(OutputFormat::M4a)
        };
        let made = converted(&source, &reencode, "made");
        let back = converted(&made, &to(OutputFormat::Wav), "back");
        let expected = converted(&source, &to(OutputFormat::Wav), "expected");
        assert_eq!(
            std::fs::read(back).unwrap(),
            std::fs::read(expected).unwrap(),
            "{input} -> M4A"
        );
    }
}

#[test]
fn ass_and_ssa_rewrite_as_themselves_without_changing_a_cue() {
    let cues =
        "1\n00:00:01,000 --> 00:00:02,500\nAmina\n\n2\n00:00:03,000 --> 00:00:04,000\nOmar\n\n";
    for (input, format) in [
        (InputFormat::Ass, OutputFormat::Ass),
        (InputFormat::Ssa, OutputFormat::Ssa),
    ] {
        assert!(allowed_outputs(input).contains(&format));
        let dir = tempfile::tempdir().unwrap();
        let srt = write(dir.path(), "cues.srt", cues.as_bytes());
        let source = converted(&srt, &to(format), "source");
        let reencode = ConvertOptions {
            csv: CsvOptions {
                encoding: Some(InputEncoding::Utf8),
                ..Default::default()
            },
            ..to(format)
        };
        let made = converted(&source, &reencode, "made");
        let expected = converted(&source, &to(OutputFormat::Srt), "expected");
        let back = converted(&made, &to(OutputFormat::Srt), "back");
        let back = std::fs::read_to_string(back).unwrap();
        assert!(back.contains("Amina") && back.contains("Omar"), "{back}");
        assert_eq!(back, std::fs::read_to_string(expected).unwrap(), "{input}");
    }
}

#[test]
fn docx_converts_to_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = write(dir.path(), "note.md", b"# Cairo\n\nAmina meets Omar.\n");
    let source = converted(&markdown, &to(OutputFormat::Docx), "source");
    let text =
        std::fs::read_to_string(converted(&source, &to(OutputFormat::PlainText), "made")).unwrap();
    assert!(
        text.contains("Cairo") && text.contains("Amina meets Omar."),
        "{text}"
    );
}
