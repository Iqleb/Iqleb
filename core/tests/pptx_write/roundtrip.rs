use iqleb_core::rich_content::write_pptx;

use super::support::{assert_slides_round_trip, corpus, modelled, read, written};

#[test]
fn every_corpus_deck_round_trips_the_modelled_subset_exactly() {
    let decks = corpus();
    assert!(decks.len() >= 6, "the corpus is missing: {decks:?}");
    for deck in decks {
        let original = modelled(&read(&deck));
        let reread = assert_slides_round_trip(&original, &deck);
        assert_eq!(original.metadata, reread.metadata, "{deck:?} metadata");
        assert_eq!(original.slide_size, reread.slide_size, "{deck:?} size");
        assert_eq!(original.masters, reread.masters, "{deck:?} masters");
        assert_eq!(original.themes, reread.themes, "{deck:?} themes");
        assert_eq!(original.media, reread.media, "{deck:?} media");
        assert_eq!(
            original.slides.len(),
            reread.slides.len(),
            "{deck:?} slides"
        );
    }
}

#[test]
fn a_second_write_of_the_same_model_has_identical_bytes() {
    for deck in corpus() {
        let model = read(&deck);
        let (_first, _, first) = written(&model);
        let (_second, _, second) = written(&model);
        assert_eq!(first, second, "{deck:?}");
    }
}

#[test]
fn writing_what_was_read_back_reproduces_the_package_bytes() {
    for deck in corpus() {
        let (_first, path, first) = written(&read(&deck));
        let (_second, _, second) = written(&read(&path));
        assert_eq!(first, second, "{deck:?}");
    }
}

#[test]
fn an_existing_destination_is_replaced_atomically_and_left_alone_on_refusal() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("deck.pptx");
    std::fs::write(&output, b"previous").unwrap();
    let mut model = read(&corpus()[0]);
    model.slide_size = Some(iqleb_core::rich_content::CanvasSize {
        width_emu: 1,
        height_emu: 1,
    });
    assert!(write_pptx(&model, &output).is_err());
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
    write_pptx(&read(&corpus()[0]), &output).unwrap();
    assert_ne!(std::fs::read(&output).unwrap(), b"previous");
}
