use std::io::Cursor;

use iqleb_core::archive::{
    open_reader, writer, ArchiveFormat, Entry, EntryKind, EntryReader, EntryWriter,
};

const CONTAINERS: [ArchiveFormat; 7] = [
    ArchiveFormat::Zip,
    ArchiveFormat::Tar,
    ArchiveFormat::TarGz,
    ArchiveFormat::TarZst,
    ArchiveFormat::TarXz,
    ArchiveFormat::TarBz2,
    ArchiveFormat::SevenZ,
];

#[test]
fn an_empty_body_written_to_an_empty_file_entry_is_accepted_by_every_container() {
    let dir = tempfile::tempdir().unwrap();
    for format in CONTAINERS {
        let mut target = writer(format).unwrap();
        let mut sink = Cursor::new(Vec::new());
        target.begin(&mut sink, None).unwrap();
        target
            .start_entry(&mut sink, &Entry::new("empty", EntryKind::File, 0))
            .unwrap();
        let written = target.write_body(&mut sink, &[]);
        assert!(written.is_ok(), "{format:?}: {written:?}");
        target.finish_entry(&mut sink).unwrap();
        target.finish(&mut sink).unwrap();
        let path = dir.path().join("out");
        std::fs::write(&path, sink.into_inner()).unwrap();
        let mut reader = open_reader(format, &path).unwrap();
        let entry = reader.next_entry().unwrap().unwrap();
        assert_eq!(entry.kind, EntryKind::File, "{format:?}");
        assert_eq!(entry.size, 0, "{format:?}");
        assert_eq!(reader.read_body(&mut [0; 16]).unwrap(), 0, "{format:?}");
        assert!(reader.next_entry().unwrap().is_none(), "{format:?}");
    }
}
