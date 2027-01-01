use iqleb_core::audio::{AudioTags, CoverArt, NumberOf, TagContainer, TagField};

fn full() -> AudioTags {
    AudioTags {
        title: Some("Title".to_string()),
        artist: Some("Artist".to_string()),
        album: Some("Album".to_string()),
        album_artist: Some("Album Artist".to_string()),
        track: Some(NumberOf {
            number: 3,
            total: Some(12),
        }),
        disc: Some(NumberOf {
            number: 1,
            total: Some(2),
        }),
        year: Some(1999),
        genre: Some("Genre".to_string()),
        comment: Some("Comment".to_string()),
        cover: Some(CoverArt {
            mime: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF],
        }),
    }
}

fn held(container: TagContainer) -> Vec<TagField> {
    TagField::ALL
        .into_iter()
        .filter(|field| container.holds(*field))
        .collect()
}

#[test]
fn the_mapping_table_for_every_container() {
    assert_eq!(held(TagContainer::Id3v2), TagField::ALL);
    assert_eq!(held(TagContainer::VorbisComment), TagField::ALL);
    assert_eq!(held(TagContainer::Mp4Ilst), TagField::ALL);
    assert_eq!(
        held(TagContainer::Aiff),
        [TagField::Title, TagField::Artist, TagField::Comment]
    );
    assert_eq!(
        held(TagContainer::Riff),
        [
            TagField::Title,
            TagField::Artist,
            TagField::Album,
            TagField::Track,
            TagField::Year,
            TagField::Genre,
            TagField::Comment
        ]
    );
    assert!(held(TagContainer::Untagged).is_empty());
}

#[test]
fn fitting_counts_what_the_target_cannot_hold_and_keeps_the_rest_unedited() {
    let (aiff, report) = full().fit_to(TagContainer::Aiff);
    assert_eq!(report.carried, 3);
    assert_eq!(report.dropped.len(), 7);
    assert_eq!(aiff.title.as_deref(), Some("Title"));
    assert_eq!(aiff.artist.as_deref(), Some("Artist"));
    assert_eq!(aiff.comment.as_deref(), Some("Comment"));
    assert_eq!(aiff.count(), 3);

    let (riff, report) = full().fit_to(TagContainer::Riff);
    assert_eq!(report.carried, 7);
    assert_eq!(
        riff.track,
        Some(NumberOf {
            number: 3,
            total: Some(12)
        })
    );
    assert_eq!(riff.year, Some(1999));

    let (none, report) = full().fit_to(TagContainer::Untagged);
    assert_eq!((report.carried, report.dropped.len()), (0, 10));
    assert_eq!(none, AudioTags::default());

    let (same, report) = full().fit_to(TagContainer::Id3v2);
    assert_eq!(same, full());
    assert!(report.dropped.is_empty());
}

#[test]
fn absent_fields_are_never_counted_as_dropped() {
    let (fitted, report) = AudioTags::default().fit_to(TagContainer::Untagged);
    assert_eq!(fitted, AudioTags::default());
    assert_eq!((report.carried, report.dropped.len()), (0, 0));
}

#[test]
fn counts_and_sizes_cover_text_and_art_separately() {
    let tags = AudioTags {
        title: Some("ab".to_string()),
        artist: Some("cde".to_string()),
        track: Some(NumberOf {
            number: 1,
            total: None,
        }),
        cover: Some(CoverArt {
            mime: "image/png".to_string(),
            data: vec![0; 5],
        }),
        ..AudioTags::default()
    };

    assert_eq!(tags.count(), 4);
    assert_eq!(tags.text_bytes(), 5);
    assert_eq!(tags.art_bytes(), 5);
    assert_eq!(
        tags.present(),
        [
            TagField::Title,
            TagField::Artist,
            TagField::Track,
            TagField::Cover
        ]
    );
}

#[test]
fn the_report_lists_dropped_fields_by_label() {
    let (_, report) = full().fit_to(TagContainer::Riff);
    assert_eq!(report.to_string(), "album artist, disc, cover art");
}
