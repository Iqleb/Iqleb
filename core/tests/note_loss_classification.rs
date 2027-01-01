use iqleb_core::NoteKind;

const TABLE: &[(NoteKind, bool, &str)] = &[
    (NoteKind::JsonWrapper, false, "jsonWrapper"),
    (NoteKind::TypeRecovery, false, "typeRecovery"),
    (NoteKind::MultiFrame, false, "multiFrame"),
    (NoteKind::FrameChosen, false, "frameChosen"),
    (NoteKind::SheetChosen, true, "sheetChosen"),
    (
        NoteKind::TransparencyFlattened,
        true,
        "transparencyFlattened",
    ),
    (NoteKind::ColorProfileDropped, true, "colorProfileDropped"),
    (NoteKind::EmptyObjects, false, "emptyObjects"),
    (NoteKind::NonTabular, false, "nonTabular"),
    (NoteKind::SuggestedDelimiter, false, "suggestedDelimiter"),
    (NoteKind::DocumentScope, false, "documentScope"),
    (
        NoteKind::UncalculatedFormulas,
        false,
        "uncalculatedFormulas",
    ),
    (NoteKind::TypeNormalized, true, "typeNormalized"),
    (NoteKind::SerialDatesKept, true, "serialDatesKept"),
    (NoteKind::NonFiniteEmptied, true, "nonFiniteEmptied"),
    (NoteKind::NonFiniteAsText, true, "nonFiniteAsText"),
    (NoteKind::IntegerPrecision, true, "integerPrecision"),
    (NoteKind::DecimalPrecision, true, "decimalPrecision"),
    (NoteKind::TimestampPrecision, true, "timestampPrecision"),
    (NoteKind::EmptyStringsAsNull, true, "emptyStringsAsNull"),
    (NoteKind::BlankHeaderRenamed, false, "blankHeaderRenamed"),
    (
        NoteKind::EmptyTableColumnsNotStored,
        true,
        "emptyTableColumnsNotStored",
    ),
    (
        NoteKind::MissingMarkersAsText,
        false,
        "missingMarkersAsText",
    ),
    (
        NoteKind::DeclaredTypeFallback,
        false,
        "declaredTypeFallback",
    ),
    (
        NoteKind::DeletedRecordsSkipped,
        false,
        "deletedRecordsSkipped",
    ),
    (
        NoteKind::StatisticalFileReport,
        false,
        "statisticalFileReport",
    ),
    (
        NoteKind::EmbeddedBinaryNotCarried,
        true,
        "embeddedBinaryNotCarried",
    ),
    (NoteKind::AudioResampled, true, "audioResampled"),
    (
        NoteKind::AudioChannelsDuplicated,
        false,
        "audioChannelsDuplicated",
    ),
    (NoteKind::AudioChannelsMixed, true, "audioChannelsMixed"),
    (NoteKind::AudioBitDepthReduced, true, "audioBitDepthReduced"),
    (NoteKind::AudioTagsDropped, true, "audioTagsDropped"),
    (NoteKind::AudioGenerationLoss, true, "audioGenerationLoss"),
    (NoteKind::AudioLossyEncode, true, "audioLossyEncode"),
    (
        NoteKind::CaptionConstructsDropped,
        true,
        "captionConstructsDropped",
    ),
    (NoteKind::CaptionTimingKept, false, "captionTimingKept"),
    (NoteKind::SvgFeaturesIgnored, true, "svgFeaturesIgnored"),
    (NoteKind::ColorModeConverted, true, "colorModeConverted"),
    (NoteKind::MissingGlyphs, true, "missingGlyphs"),
    (
        NoteKind::SvgRasterisedInPlace,
        false,
        "svgRasterisedInPlace",
    ),
    (
        NoteKind::ArchiveSpecialDropped,
        true,
        "archiveSpecialDropped",
    ),
    (
        NoteKind::ArchiveHardlinksCopied,
        true,
        "archiveHardlinksCopied",
    ),
    (NoteKind::ArchiveTimesRounded, true, "archiveTimesRounded"),
    (NoteKind::ArchiveTimesClamped, true, "archiveTimesClamped"),
    (NoteKind::ArchiveModesDropped, true, "archiveModesDropped"),
    (NoteKind::ArchiveOwnersDropped, true, "archiveOwnersDropped"),
    (NoteKind::ArchiveXattrsDropped, true, "archiveXattrsDropped"),
    (NoteKind::ArchiveWindowsNames, false, "archiveWindowsNames"),
    (
        NoteKind::ArchiveCaseCollisions,
        false,
        "archiveCaseCollisions",
    ),
    (NoteKind::ArchiveGzipMembers, false, "archiveGzipMembers"),
    (NoteKind::ArchiveIsoNames, false, "archiveIsoNames"),
    (NoteKind::VideoStreamsDropped, true, "videoStreamsDropped"),
    (NoteKind::VideoChaptersDropped, true, "videoChaptersDropped"),
    (NoteKind::VideoMetadataDropped, true, "videoMetadataDropped"),
    (NoteKind::VideoBrandFound, false, "videoBrandFound"),
    (NoteKind::CaptionTimesRounded, true, "captionTimesRounded"),
    (NoteKind::PdfTablesDetected, false, "pdfTablesDetected"),
    (
        NoteKind::PdfTablesLowConfidence,
        false,
        "pdfTablesLowConfidence",
    ),
    (NoteKind::CaptionTextEmpty, false, "captionTextEmpty"),
    (
        NoteKind::SlideObjectsUnsupported,
        true,
        "slideObjectsUnsupported",
    ),
    (NoteKind::SlideContentNotDrawn, true, "slideContentNotDrawn"),
    (
        NoteKind::SlideFontsSubstituted,
        false,
        "slideFontsSubstituted",
    ),
    (
        NoteKind::HiddenSlidesIncluded,
        false,
        "hiddenSlidesIncluded",
    ),
    (NoteKind::GeodataReport, false, "geodataReport"),
    (NoteKind::GeodataDropped, true, "geodataDropped"),
    (NoteKind::SlideChosen, false, "slideChosen"),
    (NoteKind::ComicEntriesIgnored, true, "comicEntriesIgnored"),
    (NoteKind::RawPreviewOnly, true, "rawPreviewOnly"),
    (
        NoteKind::RawPreviewColourUntagged,
        true,
        "rawPreviewColourUntagged",
    ),
    (NoteKind::FontBlocksDropped, true, "fontBlocksDropped"),
    (NoteKind::FontMemberChosen, false, "fontMemberChosen"),
    (
        NoteKind::PdfGraphicsNotReproduced,
        true,
        "pdfGraphicsNotReproduced",
    ),
    (NoteKind::PdfSlidesPositioned, false, "pdfSlidesPositioned"),
    (NoteKind::VideoStreamDamage, true, "videoStreamDamage"),
    (NoteKind::AudioFramesSkipped, true, "audioFramesSkipped"),
    (NoteKind::VideoAudioCopied, false, "videoAudioCopied"),
    (NoteKind::VideoAudioReencoded, false, "videoAudioReencoded"),
    (NoteKind::GifBytesSkipped, true, "gifBytesSkipped"),
    (NoteKind::SparseColumns, false, "sparseColumns"),
    (NoteKind::ModelFeaturesDropped, true, "modelFeaturesDropped"),
    (
        NoteKind::ModelRepresentationChanged,
        false,
        "modelRepresentationChanged",
    ),
    (NoteKind::TimestampZoneDropped, true, "timestampZoneDropped"),
    (NoteKind::DetectedEncoding, false, "detectedEncoding"),
    (NoteKind::ArchiveDataAfterEnd, true, "archiveDataAfterEnd"),
    (NoteKind::AudioEndMissing, true, "audioEndMissing"),
    (NoteKind::TitleLineAsHeader, false, "titleLineAsHeader"),
    (NoteKind::NumbersAsText, false, "numbersAsText"),
    (NoteKind::CalendarPartsDropped, true, "calendarPartsDropped"),
    (NoteKind::ValueDetailLost, true, "valueDetailLost"),
    (NoteKind::ArchiveUdfNotRead, true, "archiveUdfNotRead"),
    (NoteKind::JsonListsLeftOut, true, "jsonListsLeftOut"),
    (NoteKind::AddonNote, false, "addonNote"),
    (NoteKind::AddonLoss, true, "addonLoss"),
    (NoteKind::LabelsLeftOut, true, "labelsLeftOut"),
    (
        NoteKind::CameraDataNotCarried,
        false,
        "cameraDataNotCarried",
    ),
    (NoteKind::CaptionTextAsMarkup, true, "captionTextAsMarkup"),
    (NoteKind::EmptySheetsSkipped, false, "emptySheetsSkipped"),
    (NoteKind::JsonMembersLeftOut, false, "jsonMembersLeftOut"),
    (NoteKind::AudioSpeakersMoved, true, "audioSpeakersMoved"),
    (NoteKind::ContentLeftOut, true, "contentLeftOut"),
];

fn position(kind: NoteKind) -> usize {
    match kind {
        NoteKind::JsonWrapper => 0,
        NoteKind::TypeRecovery => 1,
        NoteKind::MultiFrame => 2,
        NoteKind::FrameChosen => 3,
        NoteKind::SheetChosen => 4,
        NoteKind::TransparencyFlattened => 5,
        NoteKind::ColorProfileDropped => 6,
        NoteKind::EmptyObjects => 7,
        NoteKind::NonTabular => 8,
        NoteKind::SuggestedDelimiter => 9,
        NoteKind::DocumentScope => 10,
        NoteKind::UncalculatedFormulas => 11,
        NoteKind::TypeNormalized => 12,
        NoteKind::SerialDatesKept => 13,
        NoteKind::NonFiniteEmptied => 14,
        NoteKind::NonFiniteAsText => 15,
        NoteKind::IntegerPrecision => 16,
        NoteKind::DecimalPrecision => 17,
        NoteKind::TimestampPrecision => 18,
        NoteKind::EmptyStringsAsNull => 19,
        NoteKind::BlankHeaderRenamed => 20,
        NoteKind::EmptyTableColumnsNotStored => 21,
        NoteKind::MissingMarkersAsText => 22,
        NoteKind::DeclaredTypeFallback => 23,
        NoteKind::DeletedRecordsSkipped => 24,
        NoteKind::StatisticalFileReport => 25,
        NoteKind::EmbeddedBinaryNotCarried => 26,
        NoteKind::AudioResampled => 27,
        NoteKind::AudioChannelsDuplicated => 28,
        NoteKind::AudioChannelsMixed => 29,
        NoteKind::AudioBitDepthReduced => 30,
        NoteKind::AudioTagsDropped => 31,
        NoteKind::AudioGenerationLoss => 32,
        NoteKind::AudioLossyEncode => 33,
        NoteKind::CaptionConstructsDropped => 34,
        NoteKind::CaptionTimingKept => 35,
        NoteKind::SvgFeaturesIgnored => 36,
        NoteKind::ColorModeConverted => 37,
        NoteKind::MissingGlyphs => 38,
        NoteKind::SvgRasterisedInPlace => 39,
        NoteKind::ArchiveSpecialDropped => 40,
        NoteKind::ArchiveHardlinksCopied => 41,
        NoteKind::ArchiveTimesRounded => 42,
        NoteKind::ArchiveTimesClamped => 43,
        NoteKind::ArchiveModesDropped => 44,
        NoteKind::ArchiveOwnersDropped => 45,
        NoteKind::ArchiveXattrsDropped => 46,
        NoteKind::ArchiveWindowsNames => 47,
        NoteKind::ArchiveCaseCollisions => 48,
        NoteKind::ArchiveGzipMembers => 49,
        NoteKind::ArchiveIsoNames => 50,
        NoteKind::VideoStreamsDropped => 51,
        NoteKind::VideoChaptersDropped => 52,
        NoteKind::VideoMetadataDropped => 53,
        NoteKind::VideoBrandFound => 54,
        NoteKind::CaptionTimesRounded => 55,
        NoteKind::PdfTablesDetected => 56,
        NoteKind::PdfTablesLowConfidence => 57,
        NoteKind::CaptionTextEmpty => 58,
        NoteKind::SlideObjectsUnsupported => 59,
        NoteKind::SlideContentNotDrawn => 60,
        NoteKind::SlideFontsSubstituted => 61,
        NoteKind::HiddenSlidesIncluded => 62,
        NoteKind::GeodataReport => 63,
        NoteKind::GeodataDropped => 64,
        NoteKind::SlideChosen => 65,
        NoteKind::ComicEntriesIgnored => 66,
        NoteKind::RawPreviewOnly => 67,
        NoteKind::RawPreviewColourUntagged => 68,
        NoteKind::FontBlocksDropped => 69,
        NoteKind::FontMemberChosen => 70,
        NoteKind::PdfGraphicsNotReproduced => 71,
        NoteKind::PdfSlidesPositioned => 72,
        NoteKind::VideoStreamDamage => 73,
        NoteKind::AudioFramesSkipped => 74,
        NoteKind::VideoAudioCopied => 75,
        NoteKind::VideoAudioReencoded => 76,
        NoteKind::GifBytesSkipped => 77,
        NoteKind::SparseColumns => 78,
        NoteKind::ModelFeaturesDropped => 79,
        NoteKind::ModelRepresentationChanged => 80,
        NoteKind::TimestampZoneDropped => 81,
        NoteKind::DetectedEncoding => 82,
        NoteKind::ArchiveDataAfterEnd => 83,
        NoteKind::AudioEndMissing => 84,
        NoteKind::TitleLineAsHeader => 85,
        NoteKind::NumbersAsText => 86,
        NoteKind::CalendarPartsDropped => 87,
        NoteKind::ValueDetailLost => 88,
        NoteKind::ArchiveUdfNotRead => 89,
        NoteKind::JsonListsLeftOut => 90,
        NoteKind::AddonNote => 91,
        NoteKind::AddonLoss => 92,
        NoteKind::LabelsLeftOut => 93,
        NoteKind::CameraDataNotCarried => 94,
        NoteKind::CaptionTextAsMarkup => 95,
        NoteKind::EmptySheetsSkipped => 96,
        NoteKind::JsonMembersLeftOut => 97,
        NoteKind::AudioSpeakersMoved => 98,
        NoteKind::ContentLeftOut => 99,
    }
}

#[test]
fn every_note_kind_has_exactly_one_row_in_declaration_order() {
    for (index, (kind, _, _)) in TABLE.iter().enumerate() {
        assert_eq!(position(*kind), index, "{kind:?}");
    }
    let last = TABLE.last().map(|(kind, _, _)| position(*kind));
    assert_eq!(last, Some(TABLE.len() - 1));
}

#[test]
fn the_loss_classification_matches_the_table() {
    for (kind, loss, _) in TABLE {
        assert_eq!(kind.is_loss(), *loss, "{kind:?}");
    }
}

#[test]
fn kind_codes_are_the_camel_case_names() {
    for (kind, _, code) in TABLE {
        assert_eq!(kind.code(), *code);
    }
}

#[test]
fn the_notes_reference_lists_every_kind_with_its_classification() {
    let notes = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/reference/notes.md"
    ))
    .unwrap();
    for (_, loss, code) in TABLE {
        let row = format!("| `{code}` | {} |", if *loss { "yes" } else { "no" });
        assert!(notes.contains(&row), "{row}");
    }
}
