mod charset;
mod header;
mod mbox;
mod mime;
mod pgp;
mod render;
mod transfer;

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};

use thiserror::Error;

use crate::document_security::{SafetyCode, SafetyError, MIB};
use crate::read::guard::Budget;

use self::header::Headers;
use self::mime::Walk;
use self::render::Builder;
use super::Document;

const MEMORY_STAGE: &str = "mail-memory";
pub const MAX_MAIL_INPUT_BYTES: usize = 64 * MIB as usize;
pub const MAX_MAIL_MESSAGES: usize = 10_000;
pub const MAX_MAIL_MIME_DEPTH: usize = 16;
pub const MAX_MAIL_PARTS: usize = 1_000;
pub const MAX_MAIL_HEADER_BYTES: usize = 256 * 1024;
pub const MAX_MAIL_HEADER_FIELDS: usize = 1_000;
pub const MAX_MAIL_FIELD_BYTES: usize = 64 * 1024;
pub const MAX_MAIL_TEXT_PART_BYTES: usize = 16 * MIB as usize;
pub const MAX_MAIL_DECODED_BYTES: usize = 64 * MIB as usize;
pub const MAX_MAIL_ATTACHMENTS_LISTED: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailKind {
    Eml,
    Mbox,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailImportReport {
    pub document: Document,
    pub messages: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum MailReadError {
    #[error("mail cannot be imported ({code} at {stage}): {message}")]
    Refused {
        code: &'static str,
        stage: &'static str,
        message: String,
    },
    #[error("mail reading was cancelled")]
    Cancelled,
}

impl MailReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Refused { code, .. } => code,
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Error)]
pub enum MailFileReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Mail(#[from] MailReadError),
}

pub(super) struct Control<'a> {
    stop: &'a dyn Fn() -> bool,
    budget: Budget,
}

impl<'a> Control<'a> {
    fn new(stop: &'a dyn Fn() -> bool) -> Self {
        Self {
            stop,
            budget: Budget::for_conversion(Path::new("mail")),
        }
    }

    pub(super) fn charge(&self, bytes: u64) -> Result<(), SafetyError> {
        self.budget.keep(MEMORY_STAGE, bytes).map_err(|_| {
            let needed = self.budget.used().saturating_add(bytes);
            SafetyError::limit(MEMORY_STAGE, "memory bytes", needed, self.budget.limit())
        })
    }

    pub(super) fn cancelled(&self) -> bool {
        (self.stop)()
    }

    pub(super) fn checkpoint(&self) -> Result<(), SafetyError> {
        if self.cancelled() {
            return Err(SafetyError::new(
                SafetyCode::Cancelled,
                "mail-control",
                "mail reading was cancelled",
            ));
        }
        Ok(())
    }
}

fn read_file_bytes(input: &Path) -> Result<(Vec<u8>, FileKey), MailFileReadError> {
    let path = input.display().to_string();
    let io = |source| MailFileReadError::Io {
        path: path.clone(),
        source,
    };
    let file = File::open(input).map_err(io)?;
    let metadata = file.metadata().map_err(io)?;
    let length = metadata.len();
    if length > MAX_MAIL_INPUT_BYTES as u64 {
        return Err(refused(SafetyError::limit(
            "mail-input",
            "mail bytes",
            length,
            MAX_MAIL_INPUT_BYTES as u64,
        ))
        .into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_MAIL_INPUT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    let key = FileKey {
        path: input.to_path_buf(),
        length,
        modified: metadata.modified().ok(),
    };
    Ok((bytes, key))
}

pub fn read_mail_file(
    input: &Path,
    kind: MailKind,
    cancelled: &dyn Fn() -> bool,
) -> Result<MailImportReport, MailFileReadError> {
    let (bytes, _) = read_file_bytes(input)?;
    Ok(read_mail_bytes(&bytes, kind, cancelled)?)
}

#[derive(Clone, PartialEq, Eq)]
struct FileKey {
    path: std::path::PathBuf,
    length: u64,
    modified: Option<std::time::SystemTime>,
}

struct Mailbox {
    bytes: Vec<u8>,
    segments: Vec<mbox::Segment>,
}

static MAILBOX: Mutex<Option<(FileKey, Arc<Mailbox>)>> = Mutex::new(None);

fn load_mailbox(input: &Path, control: &Control) -> Result<Arc<Mailbox>, MailFileReadError> {
    let metadata = std::fs::metadata(input).map_err(|source| MailFileReadError::Io {
        path: input.display().to_string(),
        source,
    })?;
    let wanted = FileKey {
        path: input.to_path_buf(),
        length: metadata.len(),
        modified: metadata.modified().ok(),
    };
    if let Some((cached, mailbox)) = MAILBOX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
    {
        if *cached == wanted {
            return Ok(Arc::clone(mailbox));
        }
    }
    let (mut bytes, key) = read_file_bytes(input)?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes.drain(..3);
    }
    let segments = mbox::split(&bytes, control).map_err(refused)?;
    let mailbox = Arc::new(Mailbox { bytes, segments });
    *MAILBOX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((key, Arc::clone(&mailbox)));
    Ok(mailbox)
}

pub fn mailbox_message_count(
    input: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<usize, MailFileReadError> {
    Ok(load_mailbox(input, &Control::new(cancelled))?
        .segments
        .len())
}

pub fn read_mailbox_message(
    input: &Path,
    index: usize,
    cancelled: &dyn Fn() -> bool,
) -> Result<MailImportReport, MailFileReadError> {
    let control = Control::new(cancelled);
    let mailbox = load_mailbox(input, &control)?;
    let total = mailbox.segments.len();
    let segment = mailbox
        .segments
        .get(index)
        .ok_or_else(|| MailReadError::Refused {
            code: "selector-out-of-range",
            stage: "mail-select",
            message: format!("message {index} does not exist: the mailbox has {total}"),
        })?;
    let message = segment.message(&mailbox.bytes);
    let mut builder = Builder::default();
    let outcome = parse(&message, &control).and_then(|(headers, collected)| {
        let rendered = render::render(Some((index + 1, total)), &headers, collected, &control)?;
        builder.commit(rendered)
    });
    outcome.map_err(refused)?;
    let document = builder.finish(true).map_err(refused)?;
    Ok(MailImportReport {
        document,
        messages: 1,
    })
}

pub fn read_mail_bytes(
    bytes: &[u8],
    kind: MailKind,
    cancelled: &dyn Fn() -> bool,
) -> Result<MailImportReport, MailReadError> {
    read(bytes, kind, &Control::new(cancelled)).map_err(refused)
}

fn refused(error: SafetyError) -> MailReadError {
    if error.code() == SafetyCode::Cancelled {
        return MailReadError::Cancelled;
    }
    MailReadError::Refused {
        code: error.code().as_str(),
        stage: error.stage(),
        message: match error.target_value() {
            Some(target) => format!("{target}: {}", error.detail()),
            None => error.detail().to_owned(),
        },
    }
}

fn read(bytes: &[u8], kind: MailKind, control: &Control) -> Result<MailImportReport, SafetyError> {
    if bytes.len() > MAX_MAIL_INPUT_BYTES {
        return Err(SafetyError::limit(
            "mail-input",
            "mail bytes",
            bytes.len() as u64,
            MAX_MAIL_INPUT_BYTES as u64,
        ));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let mut builder = Builder::default();
    let messages = match kind {
        MailKind::Eml => {
            let message = mbox::single(bytes);
            let parsed = parse(&message, control)?;
            let rendered = render::render(None, &parsed.0, parsed.1, control)?;
            builder.commit(rendered)?;
            1
        }
        MailKind::Mbox => {
            let segments = mbox::split(bytes, control)?;
            let total = segments.len();
            let mut failures = Vec::new();
            for (index, segment) in segments.iter().enumerate() {
                control.checkpoint()?;
                let message = segment.message(bytes);
                let outcome = parse(&message, control).and_then(|(headers, collected)| {
                    render::render(Some((index + 1, total)), &headers, collected, control)
                });
                match outcome {
                    Ok(rendered) => builder.commit(rendered)?,
                    Err(error) if is_global(&error) => return Err(error),
                    Err(error) => {
                        builder.unreadable(index + 1, total, &error);
                        failures.push(error);
                    }
                }
            }
            if failures.len() == total {
                return Err(failures.swap_remove(0));
            }
            total
        }
    };
    let document = builder.finish(kind == MailKind::Eml)?;
    Ok(MailImportReport { document, messages })
}

fn is_global(error: &SafetyError) -> bool {
    matches!(error.code(), SafetyCode::Cancelled | SafetyCode::TimedOut)
        || error.stage() == MEMORY_STAGE
}

fn parse(message: &[u8], control: &Control) -> Result<(Headers, mime::Collected), SafetyError> {
    let mut walk = Walk::new(control);
    let (headers, collected) = walk.message(message)?;
    Ok((headers, collected))
}
