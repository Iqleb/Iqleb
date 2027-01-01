use super::raw::{
    deflate, gzip_member, gzip_split, tar_with_raw_size, zip64_extra, GzipHeader, Member, RawZip,
    DOS_HOST,
};
use super::support::{gzip, reseal, sample_zip, Header, Tar};

pub struct Seed {
    pub target: &'static str,
    pub name: &'static str,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
    pub expect: &'static str,
}

const READS: &str = "reads";

pub fn seeder(
    target: &'static str,
    extension: &'static str,
) -> impl Fn(&'static str, &'static str, Vec<u8>) -> Seed {
    move |name, expect, bytes| Seed {
        target,
        name,
        extension,
        bytes,
        expect,
    }
}

fn sample_zip_bytes() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.zip");
    sample_zip(&path);
    std::fs::read(path).unwrap()
}

pub fn named(names: &[&[u8]]) -> Vec<u8> {
    RawZip::with(
        names
            .iter()
            .map(|name| Member::stored(name, b"x"))
            .collect(),
    )
    .build()
}

pub fn named_tar(names: &[&[u8]]) -> Vec<u8> {
    let mut tar = Tar::default();
    for name in names {
        tar.raw(Header::new(name, b'0', 1), b"x");
    }
    tar.finish()
}

fn mixed_tar() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.entry("docs/", b'5', "")
        .file("docs/readme.txt", &b"hello archive\n".repeat(200))
        .file("stored.bin", &(0..=255).collect::<Vec<u8>>())
        .entry("link", b'2', "docs/readme.txt")
        .entry("hard", b'1', "docs/readme.txt")
        .entry("pipe", b'6', "")
        .entry("device", b'3', "");
    tar.finish()
}

fn links_leaving_tar() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.entry("up", b'2', "../../outside")
        .entry("abs", b'2', "/etc/target")
        .entry("a", b'2', "b")
        .entry("b", b'2', "c")
        .entry("c", b'2', "a")
        .entry("self", b'2', "self");
    tar.finish()
}

fn nested(inner: Vec<u8>, name: &[u8]) -> Vec<u8> {
    RawZip::with(vec![Member::stored(name, &inner)]).build()
}

fn nested_tar(inner: &[u8]) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("inner.tar", inner);
    tar.finish()
}

fn many_extended_headers() -> Vec<u8> {
    let mut tar = Tar::default();
    for _ in 0..200 {
        tar.pax(&[("comment", b"x")]);
    }
    tar.file("after", b"x");
    tar.finish()
}

fn xattrs_beyond_limit() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.pax(&[("SCHILY.xattr.user.big", &vec![b'x'; 70 * 1024])])
        .file("a", b"a");
    tar.finish()
}

fn oversized_extended_header() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.raw(Header::new(b"././@PaxHeader", b'x', 2 << 20), &[]);
    tar.finish()
}

fn bad_checksum() -> Vec<u8> {
    let mut bytes = mixed_tar();
    bytes[0] ^= 0x55;
    bytes
}

pub fn truncated_inside_entry() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("a", &[7; 4096]);
    let mut bytes = tar.finish();
    bytes.truncate(512 + 1000);
    bytes
}

fn truncated_inside_header() -> Vec<u8> {
    let mut bytes = mixed_tar();
    bytes.truncate(700);
    bytes
}

pub fn entries_after_end_marker() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("kept", b"k");
    let mut bytes = tar.finish();
    let mut later = Tar::default();
    later.file("ignored", b"i");
    bytes.extend_from_slice(&later.finish());
    bytes
}

pub fn sparse() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.raw(Header::new(b"sparse", b'S', 4), b"data");
    tar.finish()
}

fn hardlink_chain() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("file", b"body")
        .entry("first", b'1', "file")
        .entry("second", b'1', "first");
    tar.finish()
}

fn gnu_long_name(length: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.gnu_long(b'L', &vec![b'n'; length]).file("short", b"x");
    tar.finish()
}

pub fn hard_links(body: &[u8], count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("file", body);
    for index in 0..count {
        tar.entry(&format!("link{index}"), b'1', "file");
    }
    tar.finish()
}

fn zip_seeds() -> Vec<Seed> {
    let zip_seed = seeder("archive_zip", "zip");
    let level = Member::deflated(b"huge", &[0; 64]);
    let over_ratio = Member {
        size: 0x7fff_0000,
        ..level.clone()
    };
    let over_total: Vec<Member> = (0..17)
        .map(|index| Member {
            size: u32::MAX - 1,
            compressed: 10 << 20,
            ..Member::stored(format!("part{index}").as_bytes(), b"")
        })
        .collect();
    let sentinel = Member {
        size: 0xffff_ffff,
        ..Member::deflated(b"sentinel", b"data")
    };
    let mut crc = Member::stored(b"crc", b"payload");
    crc.crc ^= 1;
    let mut stored_sizes = Member::stored(b"sizes", b"payload");
    stored_sizes.size += 1;
    let mut overrun = Member::stored(b"extra", b"x");
    overrun.extra = vec![0x55, 0x54, 0xff, 0x00, 1];
    let mut short_zip64 = Member::stored(b"short64", b"x");
    short_zip64.size = 0xffff_ffff;
    short_zip64.extra = vec![1, 0, 4, 0, 0, 0, 0, 0];
    let mut encrypted = Member::stored(b"secret", b"x");
    encrypted.flags = 1;
    let mut unsupported = Member::stored(b"lzma", b"x");
    unsupported.method = 14;
    let mut windows = Member::stored(b"a\\..\\..\\b", b"x");
    windows.host = DOS_HOST;
    let mut zip64_oversize = Member::stored(b"zip64", b"x");
    zip64_oversize.size = 0xffff_ffff;
    zip64_oversize.compressed = 0xffff_ffff;
    zip64_oversize.extra = zip64_extra(1 << 62, 1 << 62);
    let mut shared = RawZip::with(vec![
        Member::stored(b"one", b"shared body"),
        Member::stored(b"two", b"shared body"),
    ]);
    shared.members[1].offset = Some(0);
    let renamed = Member {
        local_name: Some(b"other".to_vec()),
        ..Member::stored(b"expected", b"x")
    };
    let missing_local = Member {
        offset: Some(3),
        ..Member::stored(b"lost", b"x")
    };
    let beyond = Member {
        offset: Some(0xffff_fff0),
        ..Member::stored(b"far", b"x")
    };
    let mut stub = vec![b'M', b'Z'];
    stub.resize(4096, 0);
    stub.extend_from_slice(&sample_zip_bytes());
    let mut cut = sample_zip_bytes();
    cut.truncate(cut.len() - 30);
    let mut disk = RawZip::with(vec![Member::stored(b"a", b"x")]);
    disk.disk = 1;
    let mut count = RawZip::with(vec![Member::stored(b"a", b"x")]);
    count.declared_entries = Some(60000);
    let mut directory = RawZip::with(vec![Member::stored(b"a", b"x")]);
    directory.directory_offset = Some(0x7fff_0000);
    let mut comment = RawZip::with(vec![Member::stored(b"a", b"x")]);
    comment.comment = vec![b'c'; 60000];
    let deep = nested(
        nested(nested(sample_zip_bytes(), b"c.zip"), b"b.zip"),
        b"a.zip",
    );
    let links = RawZip::with(vec![
        Member::symlink(b"up", b"../../outside"),
        Member::symlink(b"abs", b"/etc/target"),
        Member::symlink(b"a", b"b"),
        Member::symlink(b"b", b"c"),
        Member::symlink(b"c", b"a"),
        Member::symlink(b"self", b"self"),
    ]);
    vec![
        zip_seed("valid_mixed_entries", READS, sample_zip_bytes()),
        zip_seed("valid_nested_archive_payload", READS, deep),
        zip_seed("valid_links_leaving_the_archive", READS, links.build()),
        zip_seed("valid_empty_archive", READS, RawZip::default().build()),
        zip_seed(
            "ratio_beyond_ceiling",
            "archive-entry-ratio",
            RawZip::with(vec![over_ratio]).build(),
        ),
        zip_seed(
            "declared_total_beyond_limit",
            "archive-total-limit",
            RawZip::with(over_total).build(),
        ),
        zip_seed(
            "size_sentinel_without_zip64_field",
            "archive-entry-ratio",
            RawZip::with(vec![sentinel]).build(),
        ),
        zip_seed(
            "zip64_sizes_beyond_ceiling",
            "archive-total-limit",
            RawZip::with(vec![zip64_oversize]).build(),
        ),
        zip_seed("entry_count_beyond_directory", "read-failed", count.build()),
        zip_seed(
            "directory_offset_beyond_file",
            "read-failed",
            directory.build(),
        ),
        zip_seed("comment_at_the_field_limit", READS, comment.build()),
        zip_seed(
            "central_and_local_names_disagree",
            READS,
            RawZip::with(vec![renamed]).build(),
        ),
        zip_seed(
            "local_header_missing",
            "read-failed",
            RawZip::with(vec![missing_local]).build(),
        ),
        zip_seed(
            "local_offset_beyond_file",
            "read-failed",
            RawZip::with(vec![beyond]).build(),
        ),
        zip_seed("entries_share_data", READS, shared.build()),
        zip_seed(
            "duplicate_names",
            "archive-name-duplicate",
            named(&[b"a/b", b"a/b"]),
        ),
        zip_seed(
            "duplicate_names_after_dot_segments",
            "archive-name-duplicate",
            named(&[b"a/b", b"./a//b/"]),
        ),
        zip_seed(
            "case_colliding_names",
            READS,
            named(&[b"Readme", b"README", b"readme"]),
        ),
        zip_seed(
            "windows_reserved_names",
            READS,
            named(&[
                b"CON",
                b"aux.txt",
                b"dir/NUL.tar.gz",
                b"trailing.",
                b"d/a:b",
            ]),
        ),
        zip_seed(
            "traversal_name",
            "archive-name-parent",
            named(&[b"ok", b"a/../../b"]),
        ),
        zip_seed(
            "absolute_name",
            "archive-name-absolute",
            named(&[b"/etc/x"]),
        ),
        zip_seed(
            "drive_letter_name",
            "archive-name-drive",
            named(&[b"C:\\x"]),
        ),
        zip_seed("nul_in_name", "archive-name-nul", named(&[b"a\0b"])),
        zip_seed("empty_name", "archive-name-empty", named(&[b""])),
        zip_seed(
            "overlong_name",
            "archive-name-length",
            named(&[&[b'n'; 5000]]),
        ),
        zip_seed(
            "backslash_traversal_from_a_windows_tool",
            "archive-name-parent",
            RawZip::with(vec![windows]).build(),
        ),
        zip_seed(
            "backslash_in_a_unix_name",
            READS,
            named(&[b"a\\b", b"c\\d"]),
        ),
        zip_seed(
            "body_fails_its_crc",
            "read-failed",
            RawZip::with(vec![crc]).build(),
        ),
        zip_seed(
            "stored_sizes_disagree",
            "read-failed",
            RawZip::with(vec![stored_sizes]).build(),
        ),
        zip_seed(
            "extra_field_overruns_its_record",
            "read-failed",
            RawZip::with(vec![overrun]).build(),
        ),
        zip_seed(
            "zip64_field_too_short",
            "read-failed",
            RawZip::with(vec![short_zip64]).build(),
        ),
        zip_seed(
            "encrypted_entry",
            "archive-encrypted",
            RawZip::with(vec![encrypted]).build(),
        ),
        zip_seed(
            "unsupported_method",
            "read-failed",
            RawZip::with(vec![unsupported]).build(),
        ),
        zip_seed("self_extracting_stub", "archive-self-extracting", stub),
        zip_seed("split_archive", "archive-multi-volume", disk.build()),
        zip_seed("truncated_end_record", "read-failed", cut),
    ]
}

fn tar_seeds() -> Vec<Seed> {
    let tar_seed = seeder("archive_tar", "tar");
    let mut sparse_pax = Tar::default();
    sparse_pax
        .pax(&[("GNU.sparse.major", b"1")])
        .file("sparse", b"data");
    let mut volume = Tar::default();
    volume.raw(Header::new(b"part", b'M', 4), b"data");
    let mut pax_size = Tar::default();
    pax_size
        .pax(&[("size", u64::MAX.to_string().as_bytes())])
        .file("a", b"x");
    let mut missing = Tar::default();
    missing.entry("orphan", b'1', "nothing");
    let mut forward = Tar::default();
    forward.entry("early", b'1', "late").file("late", b"x");
    let mut unknown = Tar::default();
    unknown.raw(Header::new(b"odd", b'Z', 0), &[]);
    let mut pax_traversal = Tar::default();
    pax_traversal.pax(&[("path", b"../escape")]).file("a", b"x");
    let mut pax_duplicate = Tar::default();
    pax_duplicate
        .file("one", b"1")
        .pax(&[("path", b"one")])
        .file("two", b"2");
    let mut prefixed = Header::new(b"tail", b'0', 1).block();
    prefixed[345..347].copy_from_slice(b"..");
    reseal(&mut prefixed);
    let mut prefix_traversal = Tar::default();
    prefix_traversal.bytes.extend_from_slice(&prefixed);
    prefix_traversal.bytes.extend_from_slice(&[b'x'; 512]);
    let mut base256 = [0xff_u8; 12];
    base256[0] = 0x80;
    let mut beyond = [0_u8; 12];
    beyond[0] = 0x80;
    beyond[4] = 0x01;
    let mut negative = [0xff_u8; 12];
    negative[1] = 0xfe;
    vec![
        tar_seed("valid_mixed_entries", READS, mixed_tar()),
        tar_seed(
            "valid_nested_archive_payload",
            READS,
            nested_tar(&nested_tar(&nested_tar(&mixed_tar()))),
        ),
        tar_seed(
            "valid_links_leaving_the_archive",
            READS,
            links_leaving_tar(),
        ),
        tar_seed("valid_empty_archive", READS, Tar::default().finish()),
        tar_seed(
            "valid_many_extended_headers",
            READS,
            many_extended_headers(),
        ),
        tar_seed("valid_many_hard_links", READS, hard_links(&[3; 2048], 300)),
        tar_seed(
            "entries_after_the_end_marker",
            READS,
            entries_after_end_marker(),
        ),
        tar_seed("hard_link_to_a_hard_link", READS, hardlink_chain()),
        tar_seed(
            "hard_link_to_nothing",
            "archive-hardlink-target",
            missing.finish(),
        ),
        tar_seed(
            "hard_link_to_a_later_file",
            "archive-hardlink-target",
            forward.finish(),
        ),
        tar_seed("sparse_type", "read-failed", sparse()),
        tar_seed("sparse_extended_header", "read-failed", sparse_pax.finish()),
        tar_seed(
            "multi_volume_continuation",
            "archive-multi-volume",
            volume.finish(),
        ),
        tar_seed("unknown_entry_type", "read-failed", unknown.finish()),
        tar_seed(
            "extended_size_beyond_signed_range",
            "read-failed",
            pax_size.finish(),
        ),
        tar_seed(
            "base_256_size_beyond_entry_ceiling",
            "archive-entry-ratio",
            tar_with_raw_size(b"big", &beyond),
        ),
        tar_seed(
            "base_256_size_overflows",
            "read-failed",
            tar_with_raw_size(b"big", &base256),
        ),
        tar_seed(
            "base_256_negative_size",
            "read-failed",
            tar_with_raw_size(b"neg", &negative),
        ),
        tar_seed(
            "extended_header_beyond_limit",
            "read-failed",
            oversized_extended_header(),
        ),
        tar_seed(
            "extended_attributes_beyond_limit",
            "read-failed",
            xattrs_beyond_limit(),
        ),
        tar_seed(
            "long_name_beyond_limit",
            "archive-name-length",
            gnu_long_name(5000),
        ),
        tar_seed("long_name_within_limit", READS, gnu_long_name(3000)),
        tar_seed("bad_checksum", "read-failed", bad_checksum()),
        tar_seed(
            "truncated_inside_entry",
            "read-failed",
            truncated_inside_entry(),
        ),
        tar_seed(
            "truncated_inside_header",
            "read-failed",
            truncated_inside_header(),
        ),
        tar_seed(
            "traversal_name",
            "archive-name-parent",
            named_tar(&[b"ok", b"a/../../b"]),
        ),
        tar_seed(
            "absolute_name",
            "archive-name-absolute",
            named_tar(&[b"/etc/x"]),
        ),
        tar_seed(
            "drive_letter_name",
            "archive-name-drive",
            named_tar(&[b"c:/x"]),
        ),
        tar_seed(
            "duplicate_names",
            "archive-name-duplicate",
            named_tar(&[b"a", b"./a"]),
        ),
        tar_seed(
            "case_colliding_and_reserved_names",
            READS,
            named_tar(&[b"Readme", b"README", b"con", b"x."]),
        ),
        tar_seed(
            "extended_path_traversal",
            "archive-name-parent",
            pax_traversal.finish(),
        ),
        tar_seed(
            "extended_path_duplicates_an_earlier_name",
            "archive-name-duplicate",
            pax_duplicate.finish(),
        ),
        tar_seed(
            "prefix_field_traversal",
            "archive-name-parent",
            prefix_traversal.finish(),
        ),
    ]
}

fn targz_seeds() -> Vec<Seed> {
    let targz_seed = seeder("archive_targz", "tgz");
    let mixed = mixed_tar();
    let mut cut_member = gzip(&mixed);
    cut_member.truncate(cut_member.len() / 2);
    let mut crc = gzip(&mixed);
    let at = crc.len() - 8;
    crc[at] ^= 1;
    let mut length = gzip(&mixed);
    let at = length.len() - 4;
    length[at] ^= 1;
    let mut garbage = gzip(&mixed);
    garbage.extend_from_slice(b"trailing bytes that are not a gzip member");
    let mut padded = gzip(&mixed);
    padded.extend_from_slice(&[0; 4096]);
    let mut method = gzip(&mixed);
    method[2] = 7;
    let mut reserved = gzip(&mixed);
    reserved[3] |= 0xe0;
    let mut no_terminator = gzip_member(
        &mixed,
        &GzipHeader {
            name: Some(b"unterminated".to_vec()),
            ..GzipHeader::default()
        },
    );
    no_terminator.truncate(14);
    let many_empty: Vec<u8> = (0..1000)
        .flat_map(|_| gzip_member(b"", &GzipHeader::default()))
        .chain(gzip(&mixed))
        .collect();
    let single_bytes: Vec<u8> = mixed
        .chunks(1)
        .flat_map(|byte| gzip_member(byte, &GzipHeader::default()))
        .collect();
    vec![
        targz_seed("valid_mixed_entries", READS, gzip(&mixed)),
        targz_seed(
            "valid_members_split_mid_header",
            READS,
            gzip_split(&mixed, 7),
        ),
        targz_seed(
            "valid_header_fields",
            READS,
            gzip_member(
                &mixed,
                &GzipHeader {
                    extra: Some(b"AB\x04\x00data".to_vec()),
                    name: Some(b"name.tar".to_vec()),
                    comment: Some(b"comment".to_vec()),
                },
            ),
        ),
        targz_seed(
            "valid_extra_field_at_its_limit",
            READS,
            gzip_member(
                &mixed,
                &GzipHeader {
                    extra: Some(vec![0; 65535]),
                    ..GzipHeader::default()
                },
            ),
        ),
        targz_seed("valid_many_empty_members", READS, many_empty),
        targz_seed("valid_many_one_byte_members", READS, single_bytes),
        targz_seed("valid_hard_links", READS, gzip(&hard_links(b"body", 50))),
        targz_seed(
            "valid_nested_archive_payload",
            READS,
            gzip(&nested_tar(&gzip(&mixed))),
        ),
        targz_seed("trailing_bytes_after_a_member", "read-failed", garbage),
        targz_seed("zero_padding_after_a_member", "read-failed", padded),
        targz_seed("truncated_inside_a_member", "read-failed", cut_member),
        targz_seed("trailer_crc_mismatch", "read-failed", crc),
        targz_seed("trailer_length_mismatch", "read-failed", length),
        targz_seed("unknown_compression_method", "read-failed", method),
        targz_seed("reserved_flag_bits", "read-failed", reserved),
        targz_seed(
            "header_string_without_terminator",
            "read-failed",
            no_terminator,
        ),
        targz_seed(
            "gzip_without_a_tar",
            "read-failed",
            gzip(b"plain text, not an archive"),
        ),
        targz_seed("sparse_type", "read-failed", gzip(&sparse())),
        targz_seed(
            "traversal_name",
            "archive-name-parent",
            gzip(&named_tar(&[b"ok", b"a/../../b"])),
        ),
        targz_seed(
            "deflate_of_zero_bytes",
            "read-failed",
            gzip_member(&[], &GzipHeader::default())
                .into_iter()
                .chain(deflate(&[0]))
                .collect(),
        ),
    ]
}

fn gzip_seeds() -> Vec<Seed> {
    let gzip_seed = seeder("archive_gzip", "gz");
    let text = b"plain text kept as one file\n".repeat(40);
    let named = |name: &[u8]| {
        gzip_member(
            &text,
            &GzipHeader {
                name: Some(name.to_vec()),
                ..GzipHeader::default()
            },
        )
    };
    let mut crc = gzip_member(&text, &GzipHeader::default());
    let at = crc.len() - 8;
    crc[at] ^= 1;
    let mut length = gzip_member(&text, &GzipHeader::default());
    let at = length.len() - 4;
    length[at] ^= 1;
    let mut garbage = gzip_member(&text, &GzipHeader::default());
    garbage.extend_from_slice(b"trailing bytes that are not a gzip member");
    let mut method = gzip_member(&text, &GzipHeader::default());
    method[2] = 7;
    let mut reserved = gzip_member(&text, &GzipHeader::default());
    reserved[3] |= 0xe0;
    let mut cut_header = gzip_member(&text, &GzipHeader::default());
    cut_header.truncate(7);
    let mut cut_body = gzip_member(&text, &GzipHeader::default());
    cut_body.truncate(cut_body.len() / 2);
    let mut cut_name = named(b"unterminated");
    cut_name.truncate(14);
    let bomb = gzip_member(&vec![0_u8; 80 << 20], &GzipHeader::default());
    let members: Vec<u8> = [&text[..], b"second member", b"third member"]
        .into_iter()
        .flat_map(|part| gzip_member(part, &GzipHeader::default()))
        .collect();
    vec![
        gzip_seed("valid_text", READS, gzip(&text)),
        gzip_seed("valid_name_field", READS, named(b"notes.txt")),
        gzip_seed(
            "valid_extra_and_comment_fields",
            READS,
            gzip_member(
                &text,
                &GzipHeader {
                    extra: Some(b"AB\x04\x00data".to_vec()),
                    name: Some(b"name.txt".to_vec()),
                    comment: Some(b"comment".to_vec()),
                },
            ),
        ),
        gzip_seed("valid_members_concatenated", READS, members),
        gzip_seed("valid_empty_body", READS, gzip(b"")),
        gzip_seed("valid_name_that_is_not_utf8", READS, named(b"\xff\xfe.txt")),
        gzip_seed(
            "name_with_parent_components",
            READS,
            named(b"../../outside.txt"),
        ),
        gzip_seed("name_with_an_absolute_path", READS, named(b"/etc/target")),
        gzip_seed(
            "name_with_a_drive_letter",
            READS,
            named(b"C:\\dir\\file.txt"),
        ),
        gzip_seed(
            "name_beyond_the_length_limit",
            "archive-name-length",
            named(&[b'n'; 5000]),
        ),
        gzip_seed("trailing_bytes_after_a_member", "read-failed", garbage),
        gzip_seed("ratio_beyond_ceiling", "archive-entry-ratio", bomb),
        gzip_seed("trailer_crc_mismatch", "read-failed", crc),
        gzip_seed("trailer_length_mismatch", "read-failed", length),
        gzip_seed("unknown_compression_method", "read-failed", method),
        gzip_seed("reserved_flag_bits", "read-failed", reserved),
        gzip_seed("truncated_header", "read-failed", cut_header),
        gzip_seed("truncated_inside_the_body", "read-failed", cut_body),
        gzip_seed("header_string_without_terminator", "read-failed", cut_name),
    ]
}

pub fn seeds() -> Vec<Seed> {
    let mut seeds = zip_seeds();
    seeds.extend(gzip_seeds());
    seeds.extend(tar_seeds());
    seeds.extend(targz_seeds());
    seeds.extend(super::codec_corpus::seeds());
    seeds
}
