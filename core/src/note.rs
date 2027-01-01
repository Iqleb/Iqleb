use crate::error::{bounded_name, IqlebError};
use crate::read::dimensions::group_digits;
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

pub(crate) mod columns;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS, serde::Deserialize))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub enum NoteKind {
    JsonWrapper,
    TypeRecovery,
    MultiFrame,
    FrameChosen,
    SheetChosen,
    EmptySheetsSkipped,
    TransparencyFlattened,
    ColorProfileDropped,
    EmptyObjects,
    NonTabular,
    SuggestedDelimiter,
    DocumentScope,
    UncalculatedFormulas,
    TypeNormalized,
    SerialDatesKept,
    NonFiniteEmptied,
    NonFiniteAsText,
    IntegerPrecision,
    DecimalPrecision,
    TimestampPrecision,
    EmptyStringsAsNull,
    BlankHeaderRenamed,
    EmptyTableColumnsNotStored,
    MissingMarkersAsText,
    DeclaredTypeFallback,
    DeletedRecordsSkipped,
    StatisticalFileReport,
    EmbeddedBinaryNotCarried,
    AudioResampled,
    AudioChannelsDuplicated,
    AudioChannelsMixed,
    AudioBitDepthReduced,
    AudioTagsDropped,
    AudioGenerationLoss,
    AudioLossyEncode,
    CaptionConstructsDropped,
    CaptionTimingKept,
    SvgFeaturesIgnored,
    ColorModeConverted,
    MissingGlyphs,
    SvgRasterisedInPlace,
    ArchiveSpecialDropped,
    ArchiveHardlinksCopied,
    ArchiveTimesRounded,
    ArchiveTimesClamped,
    ArchiveModesDropped,
    ArchiveOwnersDropped,
    ArchiveXattrsDropped,
    ArchiveWindowsNames,
    ArchiveCaseCollisions,
    ArchiveGzipMembers,
    ArchiveIsoNames,
    VideoStreamsDropped,
    VideoChaptersDropped,
    VideoMetadataDropped,
    VideoBrandFound,
    CaptionTimesRounded,
    PdfTablesDetected,
    PdfTablesLowConfidence,
    CaptionTextEmpty,
    SlideObjectsUnsupported,
    SlideContentNotDrawn,
    SlideFontsSubstituted,
    HiddenSlidesIncluded,
    GeodataReport,
    GeodataDropped,
    SlideChosen,
    ComicEntriesIgnored,
    RawPreviewOnly,
    RawPreviewColourUntagged,
    FontBlocksDropped,
    FontMemberChosen,
    PdfGraphicsNotReproduced,
    PdfSlidesPositioned,
    VideoStreamDamage,
    AudioFramesSkipped,
    VideoAudioCopied,
    VideoAudioReencoded,
    GifBytesSkipped,
    SparseColumns,
    ModelFeaturesDropped,
    ModelRepresentationChanged,
    TimestampZoneDropped,
    DetectedEncoding,
    ArchiveDataAfterEnd,
    AudioEndMissing,
    TitleLineAsHeader,
    NumbersAsText,
    CalendarPartsDropped,
    ValueDetailLost,
    ArchiveUdfNotRead,
    JsonListsLeftOut,
    JsonMembersLeftOut,
    AddonNote,
    AddonLoss,
    LabelsLeftOut,
    CameraDataNotCarried,
    CaptionTextAsMarkup,
    AudioSpeakersMoved,
    ContentLeftOut,
}

impl NoteKind {
    pub fn is_loss(self) -> bool {
        match self {
            Self::TransparencyFlattened
            | Self::ColorProfileDropped
            | Self::TypeNormalized
            | Self::SerialDatesKept
            | Self::NonFiniteEmptied
            | Self::NonFiniteAsText
            | Self::IntegerPrecision
            | Self::DecimalPrecision
            | Self::TimestampPrecision
            | Self::TimestampZoneDropped
            | Self::EmptyStringsAsNull
            | Self::EmptyTableColumnsNotStored
            | Self::EmbeddedBinaryNotCarried
            | Self::CalendarPartsDropped
            | Self::AudioResampled
            | Self::AudioChannelsMixed
            | Self::AudioBitDepthReduced
            | Self::AudioTagsDropped
            | Self::AudioGenerationLoss
            | Self::AudioLossyEncode
            | Self::AudioFramesSkipped
            | Self::AudioEndMissing
            | Self::AudioSpeakersMoved
            | Self::ModelFeaturesDropped
            | Self::CaptionConstructsDropped
            | Self::CaptionTimesRounded
            | Self::CaptionTextAsMarkup
            | Self::ContentLeftOut
            | Self::SvgFeaturesIgnored
            | Self::ArchiveSpecialDropped
            | Self::ArchiveHardlinksCopied
            | Self::ArchiveTimesRounded
            | Self::ArchiveTimesClamped
            | Self::ArchiveModesDropped
            | Self::ArchiveOwnersDropped
            | Self::ArchiveXattrsDropped
            | Self::ArchiveUdfNotRead
            | Self::FontBlocksDropped
            | Self::ColorModeConverted
            | Self::GeodataDropped
            | Self::MissingGlyphs
            | Self::VideoStreamsDropped
            | Self::VideoChaptersDropped
            | Self::VideoMetadataDropped
            | Self::VideoStreamDamage
            | Self::SlideObjectsUnsupported
            | Self::SlideContentNotDrawn
            | Self::ComicEntriesIgnored
            | Self::RawPreviewOnly
            | Self::RawPreviewColourUntagged
            | Self::PdfGraphicsNotReproduced
            | Self::GifBytesSkipped
            | Self::LabelsLeftOut
            | Self::ArchiveDataAfterEnd
            | Self::ValueDetailLost
            | Self::JsonListsLeftOut
            | Self::AddonLoss
            | Self::SheetChosen => true,
            Self::JsonWrapper
            | Self::JsonMembersLeftOut
            | Self::AddonNote
            | Self::SparseColumns
            | Self::TypeRecovery
            | Self::MultiFrame
            | Self::FrameChosen
            | Self::EmptySheetsSkipped
            | Self::EmptyObjects
            | Self::NonTabular
            | Self::SuggestedDelimiter
            | Self::DetectedEncoding
            | Self::TitleLineAsHeader
            | Self::NumbersAsText
            | Self::DocumentScope
            | Self::UncalculatedFormulas
            | Self::BlankHeaderRenamed
            | Self::MissingMarkersAsText
            | Self::DeclaredTypeFallback
            | Self::DeletedRecordsSkipped
            | Self::StatisticalFileReport
            | Self::AudioChannelsDuplicated
            | Self::CaptionTimingKept
            | Self::ArchiveWindowsNames
            | Self::ArchiveCaseCollisions
            | Self::ArchiveGzipMembers
            | Self::CaptionTextEmpty
            | Self::ArchiveIsoNames
            | Self::SvgRasterisedInPlace
            | Self::PdfTablesDetected
            | Self::PdfTablesLowConfidence
            | Self::SlideFontsSubstituted
            | Self::HiddenSlidesIncluded
            | Self::PdfSlidesPositioned
            | Self::GeodataReport
            | Self::VideoBrandFound
            | Self::VideoAudioCopied
            | Self::VideoAudioReencoded
            | Self::FontMemberChosen
            | Self::ModelRepresentationChanged
            | Self::SlideChosen
            | Self::CameraDataNotCarried => false,
        }
    }

    pub fn code(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct NoteDetail {
    pub kind: NoteKind,
    pub key: Option<String>,
    pub columns: Vec<String>,
    pub count: Option<u64>,
}

impl NoteDetail {
    pub fn new(kind: NoteKind) -> Self {
        Self {
            kind,
            key: None,
            columns: Vec::new(),
            count: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub detail: NoteDetail,
    pub more: Vec<NoteDetail>,
    type_changes: Vec<ColumnChange>,
    also: Vec<Note>,
    tally: Option<PrecisionTally>,
    refusal_advice: String,
}

type ChangedCells = Vec<(usize, u64)>;

#[derive(Debug, Clone)]
pub(crate) struct PrecisionTally {
    kind: NoteKind,
    columns: Arc<[String]>,
    batches: Arc<Mutex<Vec<ChangedCells>>>,
}

impl PartialEq for PrecisionTally {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.batches, &other.batches)
    }
}

impl Eq for PrecisionTally {}

impl PrecisionTally {
    pub(crate) fn new(kind: NoteKind, columns: Arc<[String]>) -> Self {
        Self {
            kind,
            columns,
            batches: Arc::default(),
        }
    }

    pub(crate) fn deliver(&self, changed: ChangedCells) {
        self.batches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(changed);
    }

    pub(crate) fn pending(&self) -> Note {
        Note {
            tally: Some(self.clone()),
            ..Note::new(String::new(), NoteDetail::new(self.kind))
        }
    }

    fn settle(&self, batches: usize) -> Option<Note> {
        let mut counts = vec![0u64; self.columns.len()];
        for (column, cells) in self
            .batches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .take(batches)
            .flatten()
        {
            counts[*column] += cells;
        }
        let affected: Vec<(String, u64)> = self
            .columns
            .iter()
            .cloned()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .collect();
        match self.kind {
            NoteKind::DecimalPrecision => crate::write::xlsx::precision_note(
                affected,
                NoteKind::DecimalPrecision,
                "decimal",
                "a float64 column holds only about 15 significant digits.",
            ),
            kind => zone_dropped_note(affected, kind),
        }
    }
}

fn zone_dropped_note(affected: Vec<(String, u64)>, kind: NoteKind) -> Option<Note> {
    if affected.is_empty() {
        return None;
    }
    let total = affected.iter().map(|(_, count)| count).sum();
    Some(Note::new(
        format!(
            "Dropped the UTC marker (Z or +00:00) from {} in {} — the instant is kept, but the column is stored as a timestamp without a zone, so the output does not say the times are UTC.",
            crate::read::dimensions::counted(total, "timestamp"),
            listed_counts(&affected)
        ),
        NoteDetail {
            columns: affected.into_iter().map(|(column, _)| column).collect(),
            count: Some(total),
            ..NoteDetail::new(kind)
        },
    ))
}

pub(crate) fn settle(notes: Vec<Note>) -> Vec<Note> {
    notes.into_iter().filter_map(Note::settled).collect()
}

impl Note {
    pub fn new(text: impl Into<String>, detail: NoteDetail) -> Self {
        Self {
            text: text.into(),
            detail,
            more: Vec::new(),
            type_changes: Vec::new(),
            also: Vec::new(),
            tally: None,
            refusal_advice: String::new(),
        }
    }

    pub fn content_left_out(construct: &str, count: u64) -> Self {
        let construct = construct_name(construct);
        Note::new(
            format!("Left out {} ({}).", construct, group_digits(count)),
            NoteDetail {
                key: Some(construct),
                count: Some(count),
                ..NoteDetail::new(NoteKind::ContentLeftOut)
            },
        )
    }

    pub(crate) fn with_refusal_advice(mut self, advice: &str) -> Self {
        self.refusal_advice = format!(" {advice}");
        self
    }

    pub(crate) fn settled(self) -> Option<Note> {
        self.settled_through(usize::MAX)
    }

    pub(crate) fn settled_through(self, batches: usize) -> Option<Note> {
        let also = self.also;
        let head = Note {
            also: Vec::new(),
            ..self
        };
        Note::combine(
            std::iter::once(head)
                .chain(also)
                .filter_map(|note| match &note.tally {
                    Some(tally) => tally.settle(batches),
                    None => Some(note),
                })
                .collect(),
        )
    }

    pub fn combine(notes: Vec<Note>) -> Option<Note> {
        let mut notes = notes.into_iter().flat_map(|mut note| {
            let also = std::mem::take(&mut note.also);
            std::iter::once(note).chain(also)
        });
        let first = notes.next()?;
        Some(Note {
            also: notes.collect(),
            ..first
        })
    }

    pub(crate) fn sheet_chosen(chosen: &str, left_out: usize, noun: &str) -> Option<Note> {
        (left_out > 0).then(|| {
            let (others, were) = if left_out == 1 {
                (noun.to_owned(), "was")
            } else {
                (format!("{noun}s"), "were")
            };
            let count = group_digits(left_out as u64);
            let choice = format!("Another {noun} can be chosen by name (--{noun} NAME for one of them or --{noun} all for every {noun} on the command line).");
            let note = Note::new(
                format!(
                    "Converted the {noun} '{}'; {count} other {others} {were} not converted. {choice}",
                    bounded_name(chosen)
                ),
                NoteDetail {
                    count: Some(left_out as u64),
                    ..NoteDetail::new(NoteKind::SheetChosen)
                },
            );
            Note {
                refusal_advice: format!(" {count} other {others} would be left out. {choice}"),
                ..note
            }
        })
    }

    fn collect_loss(&self, kinds: &mut Vec<NoteKind>) {
        for detail in std::iter::once(&self.detail).chain(&self.more) {
            if detail.kind.is_loss() && !kinds.contains(&detail.kind) {
                kinds.push(detail.kind);
            }
        }
        for note in &self.also {
            note.collect_loss(kinds);
        }
    }

    pub(crate) fn without_decimal_text_changes(self) -> Option<Note> {
        let is_decimal_text = |change: &ColumnChange| change.class == ChangeClass::DecimalText;
        if !self.type_changes.iter().any(is_decimal_text) {
            return Some(self);
        }
        let mut kept = self.type_changes;
        kept.retain(|change| !is_decimal_text(change));
        Note::combine(
            column_changes_note(kept)
                .into_iter()
                .chain(self.also)
                .collect(),
        )
    }
}

pub(crate) fn refuse_loss(notes: &[Note], output: &Path) -> Result<(), IqlebError> {
    let mut kinds = Vec::new();
    for note in notes {
        note.collect_loss(&mut kinds);
    }
    if kinds.is_empty() {
        return Ok(());
    }
    Err(IqlebError::FidelityLoss {
        output: output.display().to_string(),
        kinds: kinds
            .into_iter()
            .map(NoteKind::code)
            .collect::<Vec<_>>()
            .join(", "),
        advice: notes
            .iter()
            .flat_map(|note| std::iter::once(note).chain(&note.also))
            .map(|note| note.refusal_advice.as_str())
            .collect(),
    })
}

pub fn split_notes(notes: impl IntoIterator<Item = Note>) -> (Vec<String>, Vec<NoteDetail>) {
    let mut more = Vec::new();
    let (texts, mut details): (Vec<_>, Vec<_>) = notes
        .into_iter()
        .flat_map(|note| {
            let also = note.also;
            std::iter::once(Note {
                also: Vec::new(),
                ..note
            })
            .chain(also)
        })
        .map(|note| {
            more.extend(note.more);
            (note.text, note.detail)
        })
        .unzip();
    details.extend(more);
    (texts, details)
}

pub(crate) fn construct_name(name: &str) -> String {
    let shown: String = name
        .chars()
        .map(|c| {
            if c.is_control() || crate::format::is_bidi_control(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    bounded_name(&shown)
}

pub(crate) const LISTED_COLUMNS: usize = 12;

pub(crate) fn listed(entries: impl ExactSizeIterator<Item = String>, separator: &str) -> String {
    let total = entries.len();
    let mut text = entries
        .take(LISTED_COLUMNS)
        .collect::<Vec<_>>()
        .join(separator);
    if total > LISTED_COLUMNS {
        text.push_str(&format!("{separator}and {} more", total - LISTED_COLUMNS));
    }
    text
}

pub(crate) fn quoted(name: &str) -> String {
    format!("'{}'", bounded_name(name))
}

pub(crate) fn listed_counts(affected: &[(String, u64)]) -> String {
    listed(
        affected
            .iter()
            .map(|(column, count)| format!("{} ({})", quoted(column), group_digits(*count))),
        ", ",
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChangeClass {
    DecimalText,
    Type,
    Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ColumnChange {
    column: String,
    class: ChangeClass,
    pub(crate) text: String,
}

impl ColumnChange {
    pub(crate) fn new(
        column: impl Into<String>,
        class: ChangeClass,
        text: impl Into<String>,
    ) -> Self {
        Self {
            column: column.into(),
            class,
            text: text.into(),
        }
    }
}

pub(crate) fn leaf_changes(
    column: &str,
    leaves: Vec<(ChangeClass, String)>,
    nested: bool,
) -> Vec<ColumnChange> {
    let (value, other): (Vec<_>, Vec<_>) = leaves
        .into_iter()
        .partition(|(class, _)| *class == ChangeClass::Value);
    let decimals_only = !nested
        && other
            .iter()
            .all(|(class, _)| *class == ChangeClass::DecimalText);
    let other_class = if decimals_only {
        ChangeClass::DecimalText
    } else {
        ChangeClass::Type
    };
    let prefix = if nested { "nested leaves " } else { "" };
    [(other_class, other), (ChangeClass::Value, value)]
        .into_iter()
        .filter(|(_, leaves)| !leaves.is_empty())
        .map(|(class, leaves)| {
            let texts: Vec<String> = leaves.into_iter().map(|(_, text)| text).collect();
            ColumnChange::new(column, class, format!("{prefix}{}", texts.join(", ")))
        })
        .collect()
}

pub(crate) fn column_changes_note(changes: Vec<ColumnChange>) -> Option<Note> {
    let (value, other): (Vec<_>, Vec<_>) = changes
        .into_iter()
        .partition(|change| change.class == ChangeClass::Value);
    let groups = [
        (NoteKind::TypeNormalized, "Changed column types", other),
        (NoteKind::ValueDetailLost, "Lost detail in columns", value),
    ];
    Note::combine(
        groups
            .into_iter()
            .filter(|(_, _, changes)| !changes.is_empty())
            .map(|(kind, lead, changes)| {
                let listed = listed(
                    changes
                        .iter()
                        .map(|change| format!("{} {}", bounded_name(&change.column), change.text)),
                    "; ",
                );
                let detail = NoteDetail {
                    columns: changes.iter().map(|change| change.column.clone()).collect(),
                    ..NoteDetail::new(kind)
                };
                Note {
                    type_changes: changes,
                    ..Note::new(format!("{lead}: {listed}"), detail)
                }
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
