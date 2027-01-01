mod cab;
mod catalog;
mod codec;
mod crew;
mod entry;
mod error;
mod formats;
mod gzip;
mod inspect;
mod iso;
mod limits;
mod names;
mod notes;
mod pipeline;
mod sevenz;
mod single;
mod space;
mod tar;
mod walk;
mod zip;

unstable_use!(crate::audio::OutputSink);
unstable_use!(cab::CabReader);
unstable_use!(codec::Codec);
unstable_use!(entry::{
    ContainerInfo, Entry, EntryKind, Owner, SpecialKind, TimeResolution, Timestamp,
});
unstable_use!(error::{ArchiveError, NameProblem, ReadError, Refusal});
unstable_use!(formats::{
    detect, open_reader, open_reader_with, writer, AnyReader, AnyWriter, ArchiveFormat,
});
unstable_use!(gzip::{GzipReader, GzipWriter});
pub(crate) use formats::open_reader_named;
pub use inspect::{ArchiveInspection, TopLevelEntry};
unstable_use!(inspect::{inspect_archive, MAX_TOP_LEVEL_NAMES});
unstable_use!(iso::IsoReader);
unstable_use!(limits::{ArchiveLimits, MAX_ENTRY_BYTES, MAX_NAME_BYTES});
pub(crate) use names::shown;
unstable_use!(names::{check_name, is_windows_reserved});
unstable_use!(notes::ArchiveNote);
pub(crate) use pipeline::read_failure;
unstable_use!(pipeline::{
    repack, ArchiveOptions, ArchiveProgress, ArchiveReport, ArchiveRequest, EntryReader,
    EntryWriter, WriterCaps, CHUNK_BYTES,
});
unstable_use!(sevenz::{SevenZReader, SevenZWriter});
unstable_use!(single::{CodecReader, CodecWriter});
unstable_use!(space::available_space);
unstable_use!(tar::{TarReader, TarWriter});
pub(crate) use walk::{walk_files, FileBody};
unstable_use!(zip::{ZipReader, ZipWriter});

fn stream_failure(error: std::io::Error) -> ReadError {
    if let Some(refusal) = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<Refusal>())
    {
        return ReadError::Refused(refusal.clone());
    }
    match error.kind() {
        std::io::ErrorKind::InvalidInput
        | std::io::ErrorKind::InvalidData
        | std::io::ErrorKind::UnexpectedEof => {
            ReadError::Damaged(format!("it is damaged or cut short ({error})"))
        }
        _ => ReadError::Io(error),
    }
}
