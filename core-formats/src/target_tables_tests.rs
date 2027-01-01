use crate::*;

#[test]
fn a_level_range_exists_exactly_for_the_archive_targets_that_take_a_level() {
    for target in OutputFormat::ALL {
        let levelled = target.family() == Family::Archive
            && !matches!(target, OutputFormat::Tar | OutputFormat::Lz4);
        assert_eq!(
            archive_level_range(target).is_some(),
            levelled,
            "{target:?}"
        );
    }
}

#[test]
fn the_default_level_lies_inside_its_range() {
    for target in OutputFormat::ALL {
        if let Some(range) = archive_level_range(target) {
            assert!(
                range.min <= range.default && range.default <= range.max,
                "{target:?}"
            );
        }
    }
}

#[test]
fn every_audio_target_and_no_other_states_what_it_keeps() {
    for target in OutputFormat::ALL {
        assert_eq!(
            audio_target_keeps(target).is_some(),
            target.family() == Family::Audio,
            "{target:?}"
        );
    }
}

#[test]
fn every_model_target_and_no_other_states_what_it_keeps() {
    for target in OutputFormat::ALL {
        assert_eq!(
            model_target_keeps(target).is_some(),
            target.family() == Family::Model,
            "{target:?}"
        );
    }
}

#[test]
fn every_caption_target_and_plain_text_state_what_they_drop() {
    for target in OutputFormat::ALL {
        let captions = target.family() == Family::Subtitle || target == OutputFormat::PlainText;
        assert_eq!(
            caption_target_drops(target).is_some(),
            captions,
            "{target:?}"
        );
    }
}

#[test]
fn caption_constructs_are_distinct() {
    for (index, construct) in CAPTION_CONSTRUCTS.iter().enumerate() {
        assert!(
            !CAPTION_CONSTRUCTS[..index].contains(construct),
            "{construct}"
        );
    }
}

#[test]
fn only_lrc_drops_end_times_and_only_some_targets_keep_styles_and_comments() {
    let drops = |target| caption_target_drops(target).unwrap();
    assert_eq!(
        drops(OutputFormat::Lrc),
        CAPTION_CONSTRUCTS[..CAPTION_CONSTRUCTS.len() - 1]
    );
    for target in OutputFormat::ALL
        .iter()
        .filter(|target| target.family() == Family::Subtitle)
    {
        let dropped = drops(*target);
        assert_eq!(
            dropped.contains(&"end-time"),
            *target == OutputFormat::Lrc,
            "{target:?}"
        );
        assert_eq!(
            dropped.contains(&"italic"),
            matches!(target, OutputFormat::Lrc | OutputFormat::Sbv),
            "{target:?}"
        );
        assert_eq!(
            dropped.contains(&"comment"),
            !matches!(
                target,
                OutputFormat::Vtt | OutputFormat::Ass | OutputFormat::Ssa
            ),
            "{target:?}"
        );
        assert_eq!(
            dropped.contains(&"control-character"),
            *target == OutputFormat::Ttml,
            "{target:?}"
        );
        assert!(dropped.contains(&"karaoke"), "{target:?}");
    }
}
