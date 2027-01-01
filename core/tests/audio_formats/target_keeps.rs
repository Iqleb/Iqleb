use iqleb_core::audio::{encoder, AuEncoding, AudioOptions, PcmEncoder, TagField};
use iqleb_core::OutputFormat;
use iqleb_formats::audio_target_keeps;

#[test]
fn the_keeps_table_states_what_each_encoder_holds() {
    let mut targets = 0;
    for target in OutputFormat::ALL {
        let Some(keeps) = audio_target_keeps(target) else {
            continue;
        };
        targets += 1;
        let encoder = encoder(target, &AudioOptions::default()).expect("an audio encoder");
        let caps = encoder.caps();
        let widest = caps.formats.iter().map(|format| format.bits()).max();
        assert_eq!(Some(keeps.max_bit_depth), widest, "{target:?}");
        let held: Vec<&str> = TagField::ALL
            .into_iter()
            .filter(|field| caps.tags.holds(*field))
            .map(TagField::label)
            .collect();
        assert_eq!(keeps.tags, held, "{target:?}");
    }
    assert!(targets >= 6);
}

#[test]
fn the_companded_depth_is_what_the_mu_law_and_a_law_encoders_hold() {
    for target in OutputFormat::ALL {
        if let Some(keeps) = audio_target_keeps(target) {
            assert_eq!(
                keeps.companded_max_bit_depth.is_some(),
                target == OutputFormat::Au,
                "{target:?}"
            );
        }
    }
    let keeps = audio_target_keeps(OutputFormat::Au).unwrap();
    for au_encoding in [AuEncoding::MuLaw, AuEncoding::ALaw] {
        let options = AudioOptions {
            au_encoding: Some(au_encoding),
            ..AudioOptions::default()
        };
        let encoder = encoder(OutputFormat::Au, &options).expect("an AU encoder");
        let caps = encoder.caps();
        assert!(caps.codec.lossy, "{au_encoding:?}");
        assert_eq!(
            keeps.companded_max_bit_depth,
            caps.formats.iter().map(|format| format.bits()).max(),
            "{au_encoding:?}"
        );
    }
}
