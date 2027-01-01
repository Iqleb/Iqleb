use std::io::Write;
use std::path::Path;

use super::catalog::Catalog;
use super::entry::{ContainerInfo, Entry, EntryKind, TimeResolution, Timestamp};
use super::error::{ArchiveError, ReadError, Refusal};
use super::limits::ArchiveLimits;
use super::names::{is_apple_double, is_mac_metadata, normalized, shown};
use super::notes::ArchiveNote;
use super::space::available_space;
use super::OutputSink;
use crate::cancel::{self, ConversionCancellation};
use crate::convert::resources::{concurrent_files, memory_share, process_resources, reserve_disk};
use crate::convert::{
    output_len, preflight_output_directory, resolves_to_same_file, OnExisting, TempOutput,
};
use crate::{Detail, IqlebError};

pub const CHUNK_BYTES: usize = 64 * 1024;
const PROGRESS_STEP_BYTES: u64 = 1 << 20;

pub trait EntryReader {
    fn container(&self) -> &ContainerInfo;
    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError>;
    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError>;
    fn working_set_bytes(&self) -> usize;

    fn notes(&self) -> Vec<ArchiveNote> {
        Vec::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriterCaps {
    pub format: &'static str,
    pub time: TimeResolution,
    pub time_range: (i64, i64),
    pub modes: bool,
    pub owners: bool,
    pub xattrs: bool,
    pub symlinks: bool,
    pub levels: Option<(u32, u32)>,
    pub stores: bool,
    pub single_entry: bool,
}

pub trait EntryWriter {
    fn caps(&self) -> &WriterCaps;
    fn prepare(&mut self, _level: Option<u32>) {}
    fn allot(&mut self, _room: usize, _jobs: usize, _cancellation: &ConversionCancellation) {}
    fn begin(&mut self, sink: &mut dyn OutputSink, level: Option<u32>) -> std::io::Result<()>;
    fn start_entry(&mut self, sink: &mut dyn OutputSink, entry: &Entry) -> std::io::Result<()>;
    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> std::io::Result<()>;
    fn finish_entry(&mut self, sink: &mut dyn OutputSink) -> std::io::Result<()>;
    fn finish(&mut self, sink: &mut dyn OutputSink) -> std::io::Result<()>;
    fn working_set_bytes(&self) -> usize;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArchiveOptions {
    pub level: Option<u32>,
    pub fail_on_loss: bool,
}

#[derive(Clone, Copy)]
pub struct ArchiveRequest<'a> {
    pub input: &'a Path,
    pub output: &'a Path,
    pub options: &'a ArchiveOptions,
    pub limits: &'a ArchiveLimits,
    pub on_existing: OnExisting,
    pub cancellation: &'a ConversionCancellation,
    pub free_space: fn(&Path) -> Option<u64>,
}

impl<'a> ArchiveRequest<'a> {
    pub fn new(
        input: &'a Path,
        output: &'a Path,
        options: &'a ArchiveOptions,
        limits: &'a ArchiveLimits,
        cancellation: &'a ConversionCancellation,
    ) -> Self {
        Self {
            input,
            output,
            options,
            limits,
            on_existing: OnExisting::Replace,
            cancellation,
            free_space: available_space,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveProgress {
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub entries_done: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveReport {
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub entries_in: u64,
    pub entries_out: u64,
    pub bytes_copied: u64,
    pub notes: Vec<ArchiveNote>,
    pub peak_memory_bytes: usize,
}

pub(super) struct Ledger {
    pub(super) budget: usize,
    pub(super) peak: usize,
}

impl Ledger {
    pub(super) fn charge(&mut self, path: &Path, bytes: usize) -> Result<(), Refusal> {
        crate::peak_memory::charge(&mut self.peak, self.budget, bytes, || Refusal::Memory {
            path: path.display().to_string(),
            bytes,
            budget: self.budget,
        })
    }
}

#[derive(Default)]
struct Losses {
    special: u64,
    hardlinks: u64,
    rounded: u64,
    clamped: u64,
    modes: u64,
    owners: u64,
    xattrs: u64,
}

impl Losses {
    fn plan(&mut self, caps: &WriterCaps, entry: &mut Entry) {
        if let Some(time) = entry.modified {
            let (low, high) = caps.time_range;
            let clamped = if time.seconds < low {
                Timestamp {
                    seconds: low,
                    nanos: 0,
                }
            } else if time.seconds > high {
                Timestamp {
                    seconds: high,
                    nanos: 0,
                }
            } else {
                time
            };
            let rounded = caps.time.truncate(clamped);
            self.clamped += u64::from(clamped != time);
            self.rounded += u64::from(clamped == time && rounded != time);
            entry.modified = Some(rounded);
        }
        if !caps.modes && entry.mode.take().is_some() {
            self.modes += 1;
        }
        if !caps.owners && entry.owner.take().is_some() {
            self.owners += 1;
        }
        if !caps.xattrs && !entry.xattrs.is_empty() {
            entry.xattrs.clear();
            self.xattrs += 1;
        }
    }

    fn notes(&self, caps: &WriterCaps, catalog: &Catalog) -> Vec<ArchiveNote> {
        let format = caps.format;
        [
            ArchiveNote::SpecialDropped {
                count: self.special,
            },
            ArchiveNote::HardlinksCopied {
                count: self.hardlinks,
            },
            ArchiveNote::TimesRounded {
                count: self.rounded,
                resolution: caps.time,
                format,
            },
            ArchiveNote::TimesClamped {
                count: self.clamped,
                format,
            },
            ArchiveNote::ModesDropped {
                count: self.modes,
                format,
            },
            ArchiveNote::OwnersDropped {
                count: self.owners,
                format,
            },
            ArchiveNote::XattrsDropped {
                count: self.xattrs,
                format,
            },
            ArchiveNote::WindowsNames {
                count: catalog.reserved,
            },
            ArchiveNote::CaseCollisions {
                count: catalog.collisions,
            },
        ]
        .into_iter()
        .filter(|note| note.count() > 0)
        .collect()
    }
}

struct Reporter {
    total: Option<u64>,
    bytes: u64,
    entries: u64,
    last: u64,
}

impl Reporter {
    fn snapshot(&self) -> ArchiveProgress {
        ArchiveProgress {
            bytes_done: self.bytes,
            bytes_total: self.total,
            entries_done: self.entries,
        }
    }

    fn copied(&mut self, bytes: u64, report: &mut impl FnMut(ArchiveProgress)) {
        self.bytes += bytes;
        let bucket = self.bytes / PROGRESS_STEP_BYTES;
        if bucket != self.last {
            self.last = bucket;
            report(self.snapshot());
        }
    }
}

pub(crate) fn read_failure(input: &Path, error: ReadError) -> IqlebError {
    match error {
        ReadError::Io(error) => IqlebError::io(input, error),
        ReadError::Cancelled => cancel::cancelled(input, cancel::DECODE),
        ReadError::Refused(refusal) => ArchiveError::Refused(refusal).into(),
        ReadError::Damaged(message) | ReadError::Unsupported(message) => {
            IqlebError::read_ours(input, message, Detail::read_refused)
        }
    }
}

fn pass_failure(input: &Path, error: ReadError) -> ArchiveError {
    match error {
        ReadError::Refused(refusal @ Refusal::TotalBytes { .. }) => ArchiveError::Refused(refusal),
        other => ArchiveError::Engine(read_failure(input, other)),
    }
}

fn write_failure(output: &Path, error: std::io::Error) -> IqlebError {
    match crate::error::ours_text(&error) {
        Some(message) => {
            IqlebError::write_ours_message(output, message.to_string(), Detail::output_refused)
        }
        None => IqlebError::write_foreign(output, error),
    }
}

pub(super) fn check_container(
    input: &Path,
    info: &ContainerInfo,
    limits: &ArchiveLimits,
) -> Result<(), Refusal> {
    if info.encrypted_headers {
        return Err(Refusal::EncryptedHeaders {
            path: input.display().to_string(),
        });
    }
    limits.check_container(input, info)
}

fn single_entry_only(input: &Path, output: &Path, caps: &WriterCaps) -> Refusal {
    Refusal::SingleEntryOnly {
        path: input.display().to_string(),
        output: output.display().to_string(),
        format: caps.format,
    }
}

fn check_level(
    output: &Path,
    source: &ContainerInfo,
    caps: &WriterCaps,
    level: Option<u32>,
) -> Result<(), Refusal> {
    let output = output.display().to_string();
    match (level, caps.levels) {
        (None, _) if source.format == caps.format => Err(Refusal::SameFormat {
            output,
            format: caps.format,
        }),
        (Some(_), None) => Err(Refusal::LevelUnsupported {
            output,
            format: caps.format,
        }),
        (Some(level), Some((min, max))) if !(min..=max).contains(&level) => {
            Err(Refusal::LevelRange {
                output,
                level,
                min,
                max,
            })
        }
        _ => Ok(()),
    }
}

pub fn repack<R: EntryReader, W: EntryWriter>(
    request: &ArchiveRequest<'_>,
    reader: &mut R,
    writer: &mut W,
    mut progress: impl FnMut(ArchiveProgress),
) -> Result<ArchiveReport, ArchiveError> {
    repack_into(request, reader, writer, &mut progress)
}

fn repack_into<R: EntryReader, W: EntryWriter>(
    request: &ArchiveRequest<'_>,
    reader: &mut R,
    writer: &mut W,
    mut progress: &mut dyn FnMut(ArchiveProgress),
) -> Result<ArchiveReport, ArchiveError> {
    let ArchiveRequest {
        input,
        output,
        options,
        limits,
        on_existing,
        cancellation,
        free_space,
    } = *request;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        }
        .into());
    }
    let container = reader.container().clone();
    check_container(input, &container, limits)?;
    check_level(output, &container, writer.caps(), options.level)?;
    writer.prepare(options.level);
    let caps = writer.caps().clone();
    if caps.single_entry
        && container
            .declared_entries
            .is_some_and(|count| count > container.mac_metadata_entries + 1)
    {
        return Err(single_entry_only(input, output, &caps).into());
    }

    let mut ledger = Ledger {
        budget: limits.memory_bytes.unwrap_or_else(memory_share),
        peak: 0,
    };
    let budget = ledger.budget;
    let jobs = process_resources().limits().0 / concurrent_files();
    let working = |reader: &R, writer: &mut W, catalog: &Catalog| {
        let held = CHUNK_BYTES + reader.working_set_bytes() + catalog.bytes;
        writer.allot(budget.saturating_sub(held), jobs, cancellation);
        held + writer.working_set_bytes()
    };
    let write_failure = |output: &Path, error: std::io::Error| {
        if cancellation.is_cancelled() {
            return cancel::cancelled(input, cancel::ENCODE);
        }
        write_failure(output, error)
    };
    let mut catalog = Catalog::default();
    ledger.charge(input, working(reader, writer, &catalog))?;

    preflight_output_directory(output)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let needed = if caps.stores {
        container.declared_bytes.unwrap_or(input_bytes)
    } else {
        input_bytes
    };
    let directory = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let (available, _hold) = reserve_disk(input, needed, cancellation, || free_space(directory))?;
    if let Some(available) = available.filter(|free| *free < needed) {
        return Err(Refusal::DiskSpace {
            output: output.display().to_string(),
            bytes: needed,
            available,
        }
        .into());
    }

    let mut reporter = Reporter {
        total: container.declared_bytes,
        bytes: 0,
        entries: 0,
        last: 0,
    };
    progress(reporter.snapshot());
    cancellation.checkpoint(input, cancel::DECODE)?;

    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| write_failure(output, e))?;
    let mut sink = crate::audio::Staging(std::io::BufWriter::new(file));
    writer
        .begin(&mut sink, options.level)
        .map_err(|e| write_failure(output, e))?;

    let mut losses = Losses::default();
    let mut buffer = vec![0_u8; CHUNK_BYTES];
    let mut entries_in = 0_u64;
    let mut metadata_skipped = 0_u64;
    let mut declared_total = 0_u64;
    loop {
        cancellation.checkpoint(input, cancel::DECODE)?;
        let Some(mut entry) = reader.next_entry().map_err(|e| pass_failure(input, e))? else {
            break;
        };
        entries_in += 1;
        limits.check_count(input, entries_in)?;
        let metadata = caps.single_entry
            && is_mac_metadata(
                &normalized(&entry.name, entry.backslash_separators),
                &entry.kind,
            );
        metadata_skipped += u64::from(metadata);
        if caps.single_entry && !metadata {
            if entries_in - metadata_skipped > 1 {
                return Err(single_entry_only(input, output, &caps).into());
            }
            if !matches!(entry.kind, EntryKind::File) {
                return Err(Refusal::NotRegularFile {
                    path: input.display().to_string(),
                    output: output.display().to_string(),
                    format: caps.format,
                    entry: shown(&entry.name),
                }
                .into());
            }
        }
        if entry.encrypted {
            return Err(Refusal::EncryptedEntry {
                path: input.display().to_string(),
                entry: shown(&entry.name),
            }
            .into());
        }
        let name = catalog.admit(input, &entry, limits.max_name_bytes)?;
        ledger.charge(input, working(reader, writer, &catalog))?;
        if metadata {
            declared_total = declared_total.saturating_add(entry.size);
            limits.check_entry(input, &entry, declared_total)?;
            losses.xattrs += u64::from(is_apple_double(&name));
            continue;
        }
        match &entry.kind {
            EntryKind::Special(_) => {
                losses.special += 1;
                continue;
            }
            EntryKind::Hardlink { target } => {
                let size = catalog
                    .link(&name, target, entry.backslash_separators)
                    .ok_or_else(|| Refusal::HardlinkTarget {
                        path: input.display().to_string(),
                        entry: shown(&entry.name),
                    })?;
                if size > limits.max_hardlink_bytes {
                    return Err(Refusal::HardlinkBytes {
                        path: input.display().to_string(),
                        entry: shown(&entry.name),
                        bytes: size,
                        limit: limits.max_hardlink_bytes,
                    }
                    .into());
                }
                entry.size = size;
                entry.kind = EntryKind::File;
                entry.compressed_size = None;
                losses.hardlinks += 1;
            }
            EntryKind::Symlink { .. } if !caps.symlinks => {
                return Err(Refusal::SymlinkUnsupported {
                    output: output.display().to_string(),
                    format: caps.format,
                    entry: shown(&entry.name),
                }
                .into());
            }
            _ => {}
        }
        if !entry.has_body() {
            entry.size = 0;
        }
        declared_total = declared_total.saturating_add(entry.size);
        limits.check_entry(input, &entry, declared_total)?;
        let declared = entry.size;
        let original = entry.name.clone();
        entry.name = name;
        entry.backslash_separators = false;
        losses.plan(&caps, &mut entry);
        writer
            .start_entry(&mut sink, &entry)
            .map_err(|e| write_failure(output, e))?;
        let mut copied = 0_u64;
        if entry.has_body() {
            loop {
                cancellation.checkpoint(input, cancel::DECODE)?;
                let read = reader
                    .read_body(&mut buffer)
                    .map_err(|e| pass_failure(input, e))?;
                if read == 0 {
                    break;
                }
                copied += read as u64;
                if copied > declared {
                    return Err(Refusal::SizeMismatch {
                        path: input.display().to_string(),
                        entry: shown(&original),
                        declared,
                        actual: copied,
                    }
                    .into());
                }
                writer
                    .write_body(&mut sink, &buffer[..read])
                    .map_err(|e| write_failure(output, e))?;
                reporter.copied(read as u64, &mut progress);
            }
        }
        if copied != declared {
            return Err(Refusal::SizeMismatch {
                path: input.display().to_string(),
                entry: shown(&original),
                declared,
                actual: copied,
            }
            .into());
        }
        writer
            .finish_entry(&mut sink)
            .map_err(|e| write_failure(output, e))?;
        reporter.entries += 1;
    }
    if caps.single_entry && entries_in == metadata_skipped {
        return Err(Refusal::NoEntries {
            path: input.display().to_string(),
            output: output.display().to_string(),
            format: caps.format,
        }
        .into());
    }
    writer
        .finish(&mut sink)
        .map_err(|e| write_failure(output, e))?;
    sink.flush().map_err(|e| write_failure(output, e))?;
    drop(sink);

    let mut notes = losses.notes(&caps, &catalog);
    notes.extend(reader.notes());
    let kinds: Vec<_> = notes
        .iter()
        .filter(|note| note.is_loss())
        .map(ArchiveNote::code)
        .collect();
    if options.fail_on_loss && !kinds.is_empty() {
        return Err(Refusal::FidelityLoss {
            output: output.display().to_string(),
            kinds: kinds.join(", "),
        }
        .into());
    }
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    progress(reporter.snapshot());

    Ok(ArchiveReport {
        input_bytes,
        output_bytes: output_len(output)?,
        entries_in,
        entries_out: reporter.entries,
        bytes_copied: reporter.bytes,
        notes,
        peak_memory_bytes: ledger.peak,
    })
}

#[cfg(test)]
mod tests;
