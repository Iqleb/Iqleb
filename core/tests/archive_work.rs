#![cfg(target_os = "linux")]
#![allow(dead_code)]

use std::sync::Mutex;

use iqleb_core::archive::{detect, ArchiveFormat, ArchiveOptions};

#[path = "archive_formats/codecs.rs"]
mod codecs;
#[path = "archive_formats/raw.rs"]
mod raw;
#[path = "archive_formats/support.rs"]
mod support;

use codecs::{archive_level, Codec};
use raw::{gzip_split, Member, RawZip};
use support::{convert_as, gzip, Header, Tar};

const SMALL: usize = 1500;
const MIB: usize = 1 << 20;
const EXPANDING_SMALL: usize = 70;
const SCALE: usize = 8;
const READ_SLACK: u64 = 256 * 1024;
const MEMORY_SLACK: u64 = 1 << 20;

static SERIAL: Mutex<()> = Mutex::new(());

struct Scenario {
    label: &'static str,
    ext: &'static str,
    target: ArchiveFormat,
    build: fn(usize) -> Vec<u8>,
}

struct Steps {
    input: u64,
    read: u64,
    peak: u64,
    copied: u64,
}

fn bytes_read() -> u64 {
    std::fs::read_to_string("/proc/self/io")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("rchar: "))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn source_format(ext: &str, input: &std::path::Path) -> ArchiveFormat {
    match ext {
        "zst" => ArchiveFormat::Zstd,
        "xz" => ArchiveFormat::Xz,
        "bz2" => ArchiveFormat::Bzip2,
        "lz4" => ArchiveFormat::Lz4,
        _ => detect(input).unwrap().expect("an archive"),
    }
}

fn steps(scenario: &Scenario, count: usize) -> Steps {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("input.{}", scenario.ext));
    let bytes = (scenario.build)(count);
    std::fs::write(&input, &bytes).unwrap();
    let output = dir.path().join("output.bin");
    let from = source_format(scenario.ext, &input);
    let options = ArchiveOptions {
        level: archive_level(scenario.target),
        fail_on_loss: false,
    };
    let before = bytes_read();
    let report = convert_as(&input, from, &output, scenario.target, &options)
        .unwrap_or_else(|failure| panic!("{}: {}", scenario.label, failure.message));
    Steps {
        input: bytes.len() as u64,
        read: bytes_read() - before,
        peak: report.peak_memory_bytes as u64,
        copied: report.bytes_copied,
    }
}

fn names(count: usize) -> impl Iterator<Item = String> {
    (0..count).map(|index| format!("dir{}/file{index}.txt", index % 7))
}

fn zip_files(count: usize) -> Vec<u8> {
    RawZip::with(
        names(count)
            .map(|name| Member::stored(name.as_bytes(), b"0123456789abcdef"))
            .collect(),
    )
    .build()
}

fn zip_deflated(count: usize) -> Vec<u8> {
    RawZip::with(
        names(count)
            .map(|name| Member::deflated(name.as_bytes(), &[b'z'; 4096]))
            .collect(),
    )
    .build()
}

fn zip_symlinks(count: usize) -> Vec<u8> {
    RawZip::with(
        names(count)
            .map(|name| Member::symlink(name.as_bytes(), b"../target"))
            .collect(),
    )
    .build()
}

fn zip_case_pairs(count: usize) -> Vec<u8> {
    RawZip::with(
        (0..count)
            .flat_map(|index| [format!("Name{index}"), format!("nAME{index}")])
            .map(|name| Member::stored(name.as_bytes(), b"x"))
            .collect(),
    )
    .build()
}

fn tar_files(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    for name in names(count) {
        tar.file(&name, b"0123456789abcdef");
    }
    tar.finish()
}

fn tar_directories(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    for name in names(count) {
        tar.entry(&format!("{name}/"), b'5', "");
    }
    tar.finish()
}

fn tar_symlinks(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    for name in names(count) {
        tar.entry(&name, b'2', "../target");
    }
    tar.finish()
}

fn tar_hardlinks(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("origin", &[5; 1024]);
    for name in names(count) {
        tar.entry(&name, b'1', "origin");
    }
    tar.finish()
}

fn tar_extended_headers(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    for _ in 0..count {
        tar.pax(&[("comment", b"x")]);
    }
    tar.file("after", b"x");
    tar.finish()
}

fn tar_long_names(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    for index in 0..count {
        tar.gnu_long(b'L', format!("{}/{index}", "n".repeat(300)).as_bytes());
        tar.raw(Header::new(b"short", b'0', 1), b"x");
    }
    tar.finish()
}

fn tgz_files(count: usize) -> Vec<u8> {
    gzip(&tar_files(count))
}

fn seeded_bytes(state: &mut u64, length: usize) -> Vec<u8> {
    (0..length)
        .map(|_| {
            *state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (*state >> 56) as u8
        })
        .collect()
}

fn tgz_hard_links(count: usize) -> Vec<u8> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut tar = Tar::default();
    for name in names(count) {
        tar.file(&name, &seeded_bytes(&mut state, 48));
    }
    let targets = names(count).collect::<Vec<_>>();
    for index in 0..count {
        let pick = seeded_bytes(&mut state, 4);
        let target = u32::from_le_bytes([pick[0], pick[1], pick[2], pick[3]]) as usize % count;
        tar.entry(&format!("links/link{index}.txt"), b'1', &targets[target]);
    }
    gzip(&tar.finish())
}

fn seeded_pick(state: &mut u64, below: usize) -> usize {
    seeded_bytes(state, 1)[0] as usize % below
}

fn zip_seeded(count: usize) -> Vec<u8> {
    let mut state = 0x7F4A_7C15_9E37_79B9_u64;
    let members = names(count)
        .map(|name| match seeded_pick(&mut state, 6) {
            0 => {
                let length = 16 + seeded_pick(&mut state, 48);
                Member::stored(name.as_bytes(), &seeded_bytes(&mut state, length))
            }
            1 => Member::deflated(name.as_bytes(), &seeded_bytes(&mut state, 16).repeat(32)),
            2 => Member::symlink(name.as_bytes(), b"../target"),
            3 => Member {
                external: 0o040755 << 16 | 0x10,
                ..Member::stored(format!("{name}/").as_bytes(), b"")
            },
            4 => Member {
                external: 0o010644 << 16,
                ..Member::stored(name.as_bytes(), b"")
            },
            _ => Member::stored(name.as_bytes(), b""),
        })
        .collect();
    RawZip::with(members).build()
}

fn tar_seeded(count: usize) -> Vec<u8> {
    let mut state = 0x4F6C_DD1D_2545_F491_u64;
    let mut tar = Tar::default();
    let mut files: Vec<String> = Vec::new();
    let mut links: Vec<String> = Vec::new();
    for name in names(count) {
        let pick = if files.is_empty() {
            0
        } else {
            seeded_pick(&mut state, 7)
        };
        match pick {
            0 => {
                let length = 16 + seeded_pick(&mut state, 584);
                tar.file(&name, &seeded_bytes(&mut state, length));
                files.push(name);
            }
            1 => {
                tar.entry(&format!("{name}/"), b'5', "");
            }
            2 => {
                let length = seeded_pick(&mut state, 700);
                let mut header = Header::new(name.as_bytes(), b'2', length as u64);
                header.link = b"../target";
                tar.raw(header, b"");
                seeded_bytes(&mut state, length);
            }
            3 => {
                let target = files[seeded_pick(&mut state, files.len())].clone();
                tar.entry(&name, b'1', &target);
                links.push(name);
            }
            4 => {
                let pool = if links.is_empty() { &files } else { &links };
                let target = pool[seeded_pick(&mut state, pool.len())].clone();
                tar.entry(&name, b'1', &target);
                links.push(name);
            }
            5 => {
                let length = seeded_pick(&mut state, 700);
                tar.raw(Header::new(name.as_bytes(), b'6', length as u64), b"");
                seeded_bytes(&mut state, length);
            }
            _ => {
                tar.pax(&[("comment", b"x")]);
                let length = 1 + seeded_pick(&mut state, 63);
                tar.file(&name, &seeded_bytes(&mut state, length));
                files.push(name);
            }
        }
    }
    tar.finish()
}

fn tgz_seeded(count: usize) -> Vec<u8> {
    gzip(&tar_seeded(count))
}

fn tgz_expanding(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("expanding.bin", &vec![0; count * MIB]);
    gzip(&tar.finish())
}

fn tgz_members(count: usize) -> Vec<u8> {
    gzip_split(&tar_files(count), count)
}

fn stream_body(count: usize) -> Vec<u8> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    seeded_bytes(&mut state, count * 256)
}

fn framed(codec: Codec, bytes: &[u8], frames: usize) -> Vec<u8> {
    let chunk = bytes.len().div_ceil(frames.max(1)).max(1);
    bytes
        .chunks(chunk)
        .flat_map(|part| codec.encode_at(1, part))
        .collect()
}

fn tar_one_file(count: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("single.bin", &stream_body(count));
    tar.finish()
}

fn tzst_files(count: usize) -> Vec<u8> {
    Codec::Zstd.encode_at(1, &tar_files(count))
}

fn txz_files(count: usize) -> Vec<u8> {
    Codec::Xz.encode_at(1, &tar_files(count))
}

fn tbz2_files(count: usize) -> Vec<u8> {
    Codec::Bzip2.encode_at(1, &tar_files(count))
}

fn tzst_frames(count: usize) -> Vec<u8> {
    framed(Codec::Zstd, &tar_files(count), count / 10)
}

fn txz_streams(count: usize) -> Vec<u8> {
    framed(Codec::Xz, &tar_files(count), count / 10)
}

fn tbz2_streams(count: usize) -> Vec<u8> {
    framed(Codec::Bzip2, &tar_files(count), count / 10)
}

fn zst_file(count: usize) -> Vec<u8> {
    Codec::Zstd.encode_at(1, &stream_body(count))
}

fn xz_file(count: usize) -> Vec<u8> {
    Codec::Xz.encode_at(1, &stream_body(count))
}

fn bz2_file(count: usize) -> Vec<u8> {
    Codec::Bzip2.encode_at(1, &stream_body(count))
}

fn lz4_file(count: usize) -> Vec<u8> {
    Codec::Lz4.encode_at(1, &stream_body(count))
}

fn zst_frames(count: usize) -> Vec<u8> {
    framed(Codec::Zstd, &stream_body(count), count / 10)
}

fn xz_streams(count: usize) -> Vec<u8> {
    framed(Codec::Xz, &stream_body(count), count / 10)
}

fn bz2_streams(count: usize) -> Vec<u8> {
    framed(Codec::Bzip2, &stream_body(count), count / 10)
}

fn lz4_frames(count: usize) -> Vec<u8> {
    framed(Codec::Lz4, &stream_body(count), count / 10)
}

const fn scenario(
    label: &'static str,
    ext: &'static str,
    target: ArchiveFormat,
    build: fn(usize) -> Vec<u8>,
) -> Scenario {
    Scenario {
        label,
        ext,
        target,
        build,
    }
}

const SCENARIOS: [Scenario; 37] = {
    use ArchiveFormat::*;
    [
        scenario("zip files", "zip", TarGz, zip_files),
        scenario("zip deflated files", "zip", TarGz, zip_deflated),
        scenario("zip symbolic links", "zip", TarGz, zip_symlinks),
        scenario("zip case-colliding names", "zip", TarGz, zip_case_pairs),
        scenario("zip seeded entry mix", "zip", TarGz, zip_seeded),
        scenario("tar seeded entry mix", "tar", Zip, tar_seeded),
        scenario("tar.gz seeded entry mix", "tgz", Zip, tgz_seeded),
        scenario("tar files", "tar", Zip, tar_files),
        scenario("tar directories", "tar", Zip, tar_directories),
        scenario("tar symbolic links", "tar", Zip, tar_symlinks),
        scenario("tar hard links", "tar", Zip, tar_hardlinks),
        scenario("tar extended headers", "tar", Zip, tar_extended_headers),
        scenario("tar long names", "tar", Zip, tar_long_names),
        scenario("tar.gz files", "tgz", Zip, tgz_files),
        scenario("tar.gz hard links", "tgz", Zip, tgz_hard_links),
        scenario("tar.gz members", "tgz", Zip, tgz_members),
        scenario("tar.zst files", "tar.zst", Zip, tzst_files),
        scenario("tar.xz files", "tar.xz", Zip, txz_files),
        scenario("tar.bz2 files", "tar.bz2", Zip, tbz2_files),
        scenario("tar.zst frames", "tar.zst", Zip, tzst_frames),
        scenario("tar.xz streams", "tar.xz", Zip, txz_streams),
        scenario("tar.bz2 streams", "tar.bz2", Zip, tbz2_streams),
        scenario("zstd file", "zst", Zip, zst_file),
        scenario("xz file", "xz", Zip, xz_file),
        scenario("bzip2 file", "bz2", Zip, bz2_file),
        scenario("lz4 file", "lz4", Zip, lz4_file),
        scenario("zstd frames", "zst", Zip, zst_frames),
        scenario("xz streams", "xz", Zip, xz_streams),
        scenario("bzip2 streams", "bz2", Zip, bz2_streams),
        scenario("lz4 frames", "lz4", Zip, lz4_frames),
        scenario("tar files into tar.zst", "tar", TarZst, tar_files),
        scenario("tar files into tar.xz", "tar", TarXz, tar_files),
        scenario("tar files into tar.bz2", "tar", TarBz2, tar_files),
        scenario("one file into zstd", "tar", Zstd, tar_one_file),
        scenario("one file into xz", "tar", Xz, tar_one_file),
        scenario("one file into bzip2", "tar", Bzip2, tar_one_file),
        scenario("one file into lz4", "tar", Lz4, tar_one_file),
    ]
};

#[test]
fn work_at_eight_times_the_entries_is_at_most_eight_times_the_work() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for scenario in &SCENARIOS {
        let small = steps(scenario, SMALL);
        let large = steps(scenario, SMALL * SCALE);
        let label = scenario.label;
        assert!(
            large.read >= small.read + (large.input - small.input) / 2,
            "{label}: the counter does not move with the input: read {} bytes of {} at N and {} of {} at 8N",
            small.read,
            small.input,
            large.read,
            large.input
        );
        assert!(
            large.read <= (SCALE as u64 + 1) * small.read + READ_SLACK,
            "{label}: read {} bytes at N and {} at 8N",
            small.read,
            large.read
        );
        assert!(
            large.peak <= SCALE as u64 * small.peak + MEMORY_SLACK,
            "{label}: peak memory {} at N and {} at 8N",
            small.peak,
            large.peak
        );
        assert!(
            large.copied <= SCALE as u64 * small.copied + 1,
            "{label}: copied {} at N and {} at 8N",
            small.copied,
            large.copied
        );
    }
}

#[test]
fn tar_gz_past_the_expansion_guard_is_refused_with_bounded_work() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut reads = Vec::new();
    for count in [EXPANDING_SMALL, EXPANDING_SMALL * SCALE] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input.tgz");
        std::fs::write(&input, tgz_expanding(count)).unwrap();
        let output = dir.path().join("output.bin");
        let options = ArchiveOptions {
            level: archive_level(ArchiveFormat::Zip),
            fail_on_loss: false,
        };
        let before = bytes_read();
        let failure = convert_as(
            &input,
            source_format("tgz", &input),
            &output,
            ArchiveFormat::Zip,
            &options,
        )
        .expect_err("a TAR.GZ past the expansion guard is refused");
        reads.push(bytes_read() - before);
        assert_eq!(failure.kind, "archive-total-limit", "{}", failure.message);
    }
    assert!(
        reads[1] <= SCALE as u64 * reads[0] + READ_SLACK,
        "read {} bytes at N and {} at 8N",
        reads[0],
        reads[1]
    );
}
