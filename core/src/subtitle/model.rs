use super::error::CaptionError;

pub const MAX_CUES: usize = 250_000;
pub const LRC_LAST_CUE_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Italic,
    Bold,
    Underline,
}

impl Style {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Italic => "i",
            Self::Bold => "b",
            Self::Underline => "u",
        }
    }

    pub(super) fn from_tag(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "i" => Some(Self::Italic),
            "b" => Some(Self::Bold),
            "u" => Some(Self::Underline),
            _ => None,
        }
    }

    pub(super) fn construct(self) -> Construct {
        match self {
            Self::Italic => Construct::Italic,
            Self::Bold => Construct::Bold,
            Self::Underline => Construct::Underline,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Text(String),
    Open(Style),
    Close(Style),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start: u64,
    pub end: u64,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Construct {
    Italic,
    Bold,
    Underline,
    HeaderText,
    CueId,
    CueSettings,
    NoteBlock,
    StyleBlock,
    RegionBlock,
    UntimedBlock,
    ClassSpan,
    VoiceSpan,
    LanguageSpan,
    Ruby,
    TimestampTag,
    StyleClass,
    UnknownTag,
    PositionTag,
    FontTag,
    Coordinates,
    Comment,
    InlineComment,
    ScriptInfo,
    StyleDefinition,
    StyleName,
    Layer,
    Colour,
    FontOverride,
    Karaoke,
    Drawing,
    Fade,
    TextlessEvent,
    EmbeddedSection,
    Metadata,
    Region,
    Styling,
    WordTimestamp,
    IdTag,
    SilenceMarker,
    UntimedLine,
    EndTime,
    JoinedLines,
    ControlCharacter,
}

impl Construct {
    pub const ALL: [Self; 43] = [
        Self::Italic,
        Self::Bold,
        Self::Underline,
        Self::HeaderText,
        Self::CueId,
        Self::CueSettings,
        Self::NoteBlock,
        Self::StyleBlock,
        Self::RegionBlock,
        Self::UntimedBlock,
        Self::ClassSpan,
        Self::VoiceSpan,
        Self::LanguageSpan,
        Self::Ruby,
        Self::TimestampTag,
        Self::StyleClass,
        Self::UnknownTag,
        Self::PositionTag,
        Self::FontTag,
        Self::Coordinates,
        Self::Comment,
        Self::InlineComment,
        Self::ScriptInfo,
        Self::StyleDefinition,
        Self::StyleName,
        Self::Layer,
        Self::Colour,
        Self::FontOverride,
        Self::Karaoke,
        Self::Drawing,
        Self::Fade,
        Self::TextlessEvent,
        Self::EmbeddedSection,
        Self::Metadata,
        Self::Region,
        Self::Styling,
        Self::WordTimestamp,
        Self::IdTag,
        Self::SilenceMarker,
        Self::UntimedLine,
        Self::EndTime,
        Self::JoinedLines,
        Self::ControlCharacter,
    ];

    pub fn carried(self) -> bool {
        matches!(self, Self::Italic | Self::Bold | Self::Underline)
    }

    pub fn key(self) -> &'static str {
        iqleb_formats::CAPTION_CONSTRUCTS[self as usize]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Italic => "italic spans (<i>)",
            Self::Bold => "bold spans (<b>)",
            Self::Underline => "underline spans (<u>)",
            Self::HeaderText => "header lines after WEBVTT",
            Self::CueId => "cue identifiers",
            Self::CueSettings => "cue settings",
            Self::NoteBlock => "NOTE blocks",
            Self::StyleBlock => "STYLE blocks",
            Self::RegionBlock => "REGION blocks",
            Self::UntimedBlock => "blocks without a timing line",
            Self::ClassSpan => "class spans (<c>)",
            Self::VoiceSpan => "voice spans (<v>)",
            Self::LanguageSpan => "language spans (<lang>)",
            Self::Ruby => "ruby annotations (<ruby>)",
            Self::TimestampTag => "inline timestamps",
            Self::StyleClass => "classes on <i>, <b> or <u>",
            Self::UnknownTag => "unknown tags",
            Self::PositionTag => "position and style tags ({\\...})",
            Self::FontTag => "font tags (<font>)",
            Self::Coordinates => "timing-line coordinates",
            Self::Comment => "comment events",
            Self::InlineComment => "comments inside cue text ({...})",
            Self::ScriptInfo => "script info and comment lines",
            Self::StyleDefinition => "style definitions",
            Self::StyleName => "events using a style other than Default",
            Self::Layer => "events on a layer other than 0",
            Self::Colour => "colour and transparency overrides",
            Self::FontOverride => "font, size, outline, shadow and shape overrides",
            Self::Karaoke => "karaoke timing tags",
            Self::Drawing => "drawing commands",
            Self::Fade => "fades, animations and event effects",
            Self::TextlessEvent => "events without text",
            Self::EmbeddedSection => "embedded fonts, graphics and other sections",
            Self::Metadata => "metadata blocks (<metadata>)",
            Self::Region => "regions and region references",
            Self::Styling => "styling other than italic, bold and underline",
            Self::WordTimestamp => "word timestamps (<mm:ss.xx>)",
            Self::IdTag => "ID tags such as [ti:] and [ar:]",
            Self::SilenceMarker => "timestamps without text",
            Self::UntimedLine => "lines without a timestamp",
            Self::EndTime => "cue end times",
            Self::JoinedLines => "line breaks inside a cue",
            Self::ControlCharacter => "control characters",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingIssue {
    ZeroDuration,
    NegativeDuration,
    OutOfOrder,
    Overlapping,
}

impl TimingIssue {
    pub const ALL: [Self; 4] = [
        Self::ZeroDuration,
        Self::NegativeDuration,
        Self::OutOfOrder,
        Self::Overlapping,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::ZeroDuration => "zero-duration",
            Self::NegativeDuration => "negative-duration",
            Self::OutOfOrder => "out-of-order",
            Self::Overlapping => "overlapping",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ZeroDuration => "end where they start",
            Self::NegativeDuration => "end before they start",
            Self::OutOfOrder => "start before the cue ahead of them",
            Self::Overlapping => "overlap the cue ahead of them",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub before: usize,
    pub start: u64,
    pub end: u64,
    pub text: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captions {
    pub cues: Vec<Cue>,
    pub comments: Vec<Comment>,
    pub metadata: Vec<(String, String)>,
    pub offset: Option<i64>,
    pub clamped: u64,
    pub open_ended: bool,
    tally: [u64; Construct::ALL.len()],
}

impl Default for Captions {
    fn default() -> Self {
        Self {
            cues: Vec::new(),
            comments: Vec::new(),
            metadata: Vec::new(),
            offset: None,
            clamped: 0,
            open_ended: false,
            tally: [0; Construct::ALL.len()],
        }
    }
}

impl Captions {
    pub(super) fn open_ended() -> Self {
        Self {
            open_ended: true,
            ..Self::default()
        }
    }

    pub(super) fn count(&mut self, construct: Construct) {
        self.tally[construct as usize] += 1;
    }

    pub(super) fn push_comment(&mut self, comment: Comment) -> Result<(), CaptionError> {
        if self.comments.len() == MAX_CUES {
            return Err(CaptionError::TooManyCues { limit: MAX_CUES });
        }
        self.comments.push(comment);
        Ok(())
    }

    pub(super) fn push(&mut self, cue: Cue) -> Result<(), CaptionError> {
        if self.cues.len() == MAX_CUES {
            return Err(CaptionError::TooManyCues { limit: MAX_CUES });
        }
        self.cues.push(cue);
        Ok(())
    }

    pub fn constructs(&self) -> Vec<(Construct, u64)> {
        Construct::ALL
            .into_iter()
            .map(|construct| (construct, self.tally[construct as usize]))
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    pub fn timing_issues(&self) -> Vec<(TimingIssue, u64)> {
        let mut counts = [0u64; TimingIssue::ALL.len()];
        for (index, cue) in self.cues.iter().enumerate() {
            if cue.end == cue.start {
                counts[TimingIssue::ZeroDuration as usize] += 1;
            } else if cue.end < cue.start {
                counts[TimingIssue::NegativeDuration as usize] += 1;
            }
            let Some(previous) = index.checked_sub(1).map(|at| &self.cues[at]) else {
                continue;
            };
            if cue.start < previous.start {
                counts[TimingIssue::OutOfOrder as usize] += 1;
            } else if cue.start < previous.end {
                counts[TimingIssue::Overlapping as usize] += 1;
            }
        }
        TimingIssue::ALL
            .into_iter()
            .map(|issue| (issue, counts[issue as usize]))
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    pub fn span(&self) -> Option<(u64, u64)> {
        let start = self.cues.iter().map(|cue| cue.start.min(cue.end)).min()?;
        let end = self.cues.iter().map(|cue| cue.start.max(cue.end)).max()?;
        Some((start, end))
    }
}
