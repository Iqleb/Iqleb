use std::io::{Cursor, Read, Write};

use iqleb_core::archive::{
    detect, open_reader, ArchiveFormat, Entry, EntryKind, EntryReader, EntryWriter, Owner,
    Timestamp, ZipWriter,
};

use super::support::{
    convert, converted, find_all, level, list, sample_bodies, sample_zip, zip_options, Header, Tar,
    CENTRAL,
};

#[test]
fn zip_output_is_read_back_by_an_independent_reader() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.zip");
    sample_zip(&source);
    let tar = dir.path().join("middle.tar");
    converted(&source, &tar, ArchiveFormat::Tar);
    for (name, options) in [("deflate.zip", level(9)), ("stored.zip", level(0))] {
        let output = dir.path().join(name);
        convert(&tar, &output, ArchiveFormat::Zip, &options).unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&output).unwrap()).unwrap();
        for (entry_name, body) in sample_bodies() {
            let mut file = archive.by_name(entry_name).unwrap();
            let mut read = Vec::new();
            file.read_to_end(&mut read).unwrap();
            assert_eq!(read, body, "{entry_name} in {name}");
            assert_eq!(file.unix_mode().map(|mode| mode & 0o777), Some(0o640));
        }
        assert!(archive.by_name("docs/").unwrap().is_dir());
        assert!(archive.by_name("link").unwrap().is_symlink());
    }
}

#[test]
fn utf8_names_carry_the_utf8_flag_and_ascii_names_do_not() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.zip");
    sample_zip(&source);
    let tar = dir.path().join("middle.tar");
    converted(&source, &tar, ArchiveFormat::Tar);
    let output = dir.path().join("out.zip");
    converted(&tar, &output, ArchiveFormat::Zip);
    let bytes = std::fs::read(&output).unwrap();
    let flags: Vec<u16> = find_all(&bytes, CENTRAL)
        .into_iter()
        .map(|at| u16::from_le_bytes([bytes[at + 8], bytes[at + 9]]))
        .collect();
    assert_eq!(flags[1] & 0x800, 0);
    assert_eq!(flags[3] & 0x800, 0x800);
}

#[test]
fn long_names_long_links_big_ids_and_xattrs_survive_tar_through_pax() {
    let dir = tempfile::tempdir().unwrap();
    let long = format!("{}/{}", "a".repeat(120), "b".repeat(120));
    let target = "t".repeat(150);
    let mut tar = Tar::default();
    tar.pax(&[
        ("path", long.as_bytes()),
        ("uid", b"9000000"),
        ("mtime", b"1600000000.5"),
        ("SCHILY.xattr.user.k", b"v"),
    ])
    .file("x", b"long")
    .pax(&[("linkpath", target.as_bytes())])
    .entry("sym", b'2', "");
    let input = dir.path().join("in.tar");
    std::fs::write(&input, tar.finish()).unwrap();
    let output = dir.path().join("out.tar.gz");
    converted(&input, &output, ArchiveFormat::TarGz);
    let listed = list(&output);
    assert_eq!(listed[0].entry.name, long.as_bytes());
    assert_eq!(listed[0].body, b"long");
    assert_eq!(
        listed[0].entry.owner,
        Some(Owner {
            uid: 9_000_000,
            gid: 100
        })
    );
    assert_eq!(
        listed[0].entry.modified,
        Some(Timestamp {
            seconds: 1_600_000_000,
            nanos: 500_000_000
        })
    );
    assert_eq!(
        listed[0].entry.xattrs,
        [(b"user.k".to_vec(), b"v".to_vec())]
    );
    assert_eq!(
        listed[1].entry.kind,
        EntryKind::Symlink {
            target: target.into_bytes()
        }
    );
}

#[test]
fn plain_xattr_names_stay_schily_and_others_use_libarchive() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.pax(&[("SCHILY.xattr.user.pl~ain", b"p")])
        .file("plain", b"1")
        .pax(&[
            ("LIBARCHIVE.xattr.user.a%3Db%25c%20d%C3%A9", b"dj0x"),
            ("LIBARCHIVE.xattr.user.other", b"bw"),
        ])
        .file("odd", b"2");
    let input = dir.path().join("in.tar");
    std::fs::write(&input, tar.finish()).unwrap();
    let output = dir.path().join("out.tar.gz");
    converted(&input, &output, ArchiveFormat::TarGz);
    let plain = dir.path().join("plain.tar");
    converted(&output, &plain, ArchiveFormat::Tar);
    let bytes = std::fs::read(&plain).unwrap();
    for (record, count) in [
        (&b"SCHILY.xattr.user.pl~ain=p\n"[..], 1),
        (b"LIBARCHIVE.xattr.user.a%3Db%25c%20d%C3%A9=dj0x\n", 1),
        (b"LIBARCHIVE.xattr.user.other=bw\n", 1),
        (b"SCHILY.xattr.user.other=o\n", 1),
        (b"SCHILY.xattr.user.a", 0),
    ] {
        assert_eq!(
            find_all(&bytes, record).len(),
            count,
            "{}",
            String::from_utf8_lossy(record)
        );
    }
    let listed = list(&plain);
    assert_eq!(
        listed[0].entry.xattrs,
        [(b"user.pl~ain".to_vec(), b"p".to_vec())]
    );
    assert_eq!(
        listed[1].entry.xattrs,
        [
            ("user.a=b%c d\u{e9}".as_bytes().to_vec(), b"v=1".to_vec()),
            (b"user.other".to_vec(), b"o".to_vec()),
        ]
    );
}

#[test]
fn ustar_names_up_to_255_bytes_split_without_pax() {
    let dir = tempfile::tempdir().unwrap();
    let name = format!("{}/{}", "p".repeat(150), "n".repeat(99));
    let mut tar = Tar::default();
    tar.pax(&[("path", name.as_bytes())]).file("x", b"s");
    let input = dir.path().join("in.tar");
    std::fs::write(&input, tar.finish()).unwrap();
    let output = dir.path().join("out.tgz");
    convert(&input, &output, ArchiveFormat::TarGz, &level(1)).unwrap();
    let mut plain = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(&output).unwrap())
        .read_to_end(&mut plain)
        .unwrap();
    assert_eq!(plain[156], b'0');
    assert_eq!(list(&output)[0].entry.name, name.as_bytes());
}

#[test]
fn tar_gz_output_is_detected_as_tar_gz() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.zip");
    sample_zip(&source);
    let output = dir.path().join("out.tar.gz");
    converted(&source, &output, ArchiveFormat::TarGz);
    assert_eq!(detect(&output).unwrap(), Some(ArchiveFormat::TarGz));
    let output = dir.path().join("out.tar");
    converted(&source, &output, ArchiveFormat::Tar);
    assert_eq!(detect(&output).unwrap(), Some(ArchiveFormat::Tar));
}

#[test]
fn entries_above_four_gib_get_zip64_records() {
    let mut writer = ZipWriter::new();
    let mut sink = Cursor::new(Vec::new());
    writer.begin(&mut sink, Some(0)).unwrap();
    let mut entry = Entry::new("big", EntryKind::File, 5 << 30);
    entry.modified = Some(Timestamp {
        seconds: 1_600_000_000,
        nanos: 0,
    });
    writer.start_entry(&mut sink, &entry).unwrap();
    let local = sink.get_ref().clone();
    assert_eq!(u16::from_le_bytes([local[4], local[5]]), 45);
    assert_eq!(u16::from_le_bytes([local[28], local[29]]), 29);
    assert_eq!(&local[33..37], &[1, 0, 16, 0]);
    assert_eq!(&local[53..58], &[0x55, 0x54, 5, 0, 1]);
    assert_eq!(&local[58..62], &1_600_000_000_i32.to_le_bytes());
    writer.finish_entry(&mut sink).unwrap();
    writer.finish(&mut sink).unwrap();
}

#[test]
#[ignore = "writes and reads a 5 GiB archive; run with --ignored to exercise ZIP64 end to end"]
fn a_five_gib_pax_sized_tar_entry_round_trips_through_zip64() {
    let dir = tempfile::tempdir().unwrap();
    let size: u64 = 5 << 30;
    let input = dir.path().join("big.tar");
    {
        use std::io::Write;
        let mut file = std::io::BufWriter::new(std::fs::File::create(&input).unwrap());
        let mut tar = Tar::default();
        tar.pax(&[("size", size.to_string().as_bytes())]);
        file.write_all(&tar.bytes).unwrap();
        file.write_all(&Header::new(b"big.bin", b'0', 0).block())
            .unwrap();
        let chunk = vec![0x5a_u8; 1 << 20];
        for _ in 0..(size >> 20) {
            file.write_all(&chunk).unwrap();
        }
        file.write_all(&[0; 1024]).unwrap();
    }
    let zip = dir.path().join("big.zip");
    convert(&input, &zip, ArchiveFormat::Zip, &level(1)).unwrap();
    let back = dir.path().join("back.tar");
    converted(&zip, &back, ArchiveFormat::Tar);
    assert_eq!(std::fs::metadata(&back).unwrap().len(), 512 + size + 1024);
}

#[test]
#[ignore = "writes an 8 GiB stored ZIP64 entry and an 8 GiB TAR; run with --ignored to exercise the TAR writer's pax size record"]
fn a_zip64_entry_above_the_octal_size_limit_gets_a_pax_size_record_in_tar() {
    let dir = tempfile::tempdir().unwrap();
    let size: u64 = 0o777_7777_7777 + 1;
    let zip = dir.path().join("big.zip");
    {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        writer
            .start_file(
                "big.bin",
                zip_options(zip::CompressionMethod::Stored).large_file(true),
            )
            .unwrap();
        std::io::copy(&mut std::io::repeat(0).take(size), &mut writer).unwrap();
        writer.finish().unwrap().flush().unwrap();
    }
    let tar = dir.path().join("big.tar");
    converted(&zip, &tar, ArchiveFormat::Tar);
    let mut head = [0_u8; 1024];
    std::fs::File::open(&tar)
        .unwrap()
        .read_exact(&mut head)
        .unwrap();
    assert_eq!(head[156], b'x');
    let record = format!(" size={size}\n");
    assert_eq!(find_all(&head[512..], record.as_bytes()).len(), 1);
    let mut reader = open_reader(ArchiveFormat::Tar, &tar).unwrap();
    let entry = reader.next_entry().unwrap().unwrap();
    assert_eq!(entry.name, b"big.bin");
    assert_eq!(entry.size, size);
    let mut buf = vec![0_u8; 1 << 20];
    let mut read = 0_u64;
    loop {
        let got = reader.read_body(&mut buf).unwrap();
        if got == 0 {
            break;
        }
        assert!(buf[..got].iter().all(|byte| *byte == 0));
        read += got as u64;
    }
    assert_eq!(read, size);
    assert!(reader.next_entry().unwrap().is_none());
}
