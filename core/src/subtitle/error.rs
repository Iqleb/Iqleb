use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptionError {
    NotWebVtt,
    MissingTiming { line: usize },
    BadTiming { line: usize, text: String },
    BeyondSrtRange { cue: usize, at: String },
    TooManyCues { limit: usize },
    BeyondAssRange { cue: usize, at: String },
    BeyondClockRange { cue: usize, at: String },
    NotAss,
    BadFormat { line: usize, problem: &'static str },
    EventBeforeFormat { line: usize },
    ShortEvent { line: usize, expected: usize },
    OverrideTooLong { line: usize, limit: usize },
    TooManySections { limit: usize },
    TooManyStyles { limit: usize },
    BadMicroDvd { line: usize },
    FrameRateRequired { writing: bool },
    NotTtml,
    Xml { detail: String },
    BadTtmlTime { text: String },
    BadOffset { line: usize, text: String },
    LineTooLong { line: usize, limit: usize },
    TooManyLines { limit: usize },
    TooMuchText { limit: usize },
    BeyondLrcRange { cue: usize, at: String },
    LrcLineTooLong { cue: usize, limit: usize },
    BeyondVttRange { cue: usize, at: String },
    BeyondMicroDvdRange { cue: usize, at: String },
}

impl fmt::Display for CaptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWebVtt => f.write_str("the first line does not start with WEBVTT"),
            Self::MissingTiming { line } => write!(
                f,
                "line {line} starts a cue, but neither it nor the line after a cue number is a timing line such as 00:00:01,000 --> 00:00:02,000"
            ),
            Self::BadTiming { line, text } => write!(
                f,
                "line {line} has a timing line Iqleb cannot read: '{text}'"
            ),
            Self::BeyondSrtRange { cue, at } => write!(
                f,
                "cue {cue} reaches {at}, beyond 99:59:59,999, the latest time SRT can hold"
            ),
            Self::TooManyCues { limit } => write!(
                f,
                "the file holds more than {limit} cues, the most Iqleb converts"
            ),
            Self::BeyondAssRange { cue, at } => write!(
                f,
                "cue {cue} reaches {at}, beyond 9:59:59.99, the latest time ASS and SSA can hold"
            ),
            Self::BeyondClockRange { cue, at } => write!(
                f,
                "cue {cue} reaches {at}, beyond 999999999:59:59.999, the latest SBV and TTML time Iqleb reads"
            ),
            Self::NotAss => f.write_str("the file has no [Events] section"),
            Self::BadFormat { line, problem } => {
                write!(f, "line {line} has a Format line Iqleb cannot use: {problem}")
            }
            Self::EventBeforeFormat { line } => write!(
                f,
                "line {line} is an event, but no Format line precedes it in [Events]"
            ),
            Self::ShortEvent { line, expected } => write!(
                f,
                "line {line} has fewer than the {expected} fields its Format line lists"
            ),
            Self::OverrideTooLong { line, limit } => write!(
                f,
                "line {line} has an override block longer than {limit} bytes, the most Iqleb reads"
            ),
            Self::TooManySections { limit } => write!(
                f,
                "the file holds more than {limit} sections, the most Iqleb converts"
            ),
            Self::TooManyStyles { limit } => write!(
                f,
                "the file defines more than {limit} styles, the most Iqleb converts"
            ),
            Self::BadMicroDvd { line } => write!(
                f,
                "line {line} is not a MicroDVD line such as {{25}}{{75}}text"
            ),
            Self::FrameRateRequired { writing: false } => f.write_str(
                "MicroDVD times are frame numbers and the file declares no frame rate in a first entry such as {1}{1}23.976; set the frame rate when you convert it, for example 23.976 ('iqleb convert --frame-rate 23.976' on the command line)",
            ),
            Self::FrameRateRequired { writing: true } => f.write_str(
                "MicroDVD times are frame numbers, so writing MicroDVD needs a frame rate, for example 23.976 (--frame-rate 23.976 on the command line)",
            ),
            Self::NotTtml => f.write_str("the root element is not <tt>"),
            Self::Xml { detail } => write!(f, "the XML is not usable: {detail}"),
            Self::BadTtmlTime { text } => write!(
                f,
                "the time expression '{text}' is not one Iqleb reads (frame and tick forms need frameRate and tickRate declared on <tt>)"
            ),
            Self::BadOffset { line, text } => write!(
                f,
                "line {line} has an offset tag Iqleb cannot read: '{text}'; it must be a number of milliseconds such as [offset:+500]"
            ),
            Self::LineTooLong { line, limit } => write!(
                f,
                "line {line} is longer than {limit} bytes, the longest line Iqleb converts"
            ),
            Self::TooManyLines { limit } => write!(
                f,
                "the file holds more than {limit} lines, the most Iqleb converts"
            ),
            Self::TooMuchText { limit } => write!(
                f,
                "the cues hold more than {} MiB of text once repeated timestamps are expanded, the most Iqleb converts",
                limit / (1024 * 1024)
            ),
            Self::BeyondLrcRange { cue, at } => write!(
                f,
                "cue {cue} starts at {at}, beyond 999:59.99, the latest time LRC can hold"
            ),
            Self::LrcLineTooLong { cue, limit } => write!(
                f,
                "cue {cue} makes an LRC line longer than {limit} bytes, the longest LRC line Iqleb reads"
            ),
            Self::BeyondVttRange { cue, at } => write!(
                f,
                "cue {cue} reaches {at}, beyond 999999999:59:59.999, the latest WebVTT time Iqleb reads"
            ),
            Self::BeyondMicroDvdRange { cue, at } => write!(
                f,
                "cue {cue} reaches {at}, beyond frame 9999999999, the highest MicroDVD frame number Iqleb reads"
            ),
        }
    }
}

impl std::error::Error for CaptionError {}
