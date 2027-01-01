use std::sync::OnceLock;

use liblzma::stream::Check;
use lz4_flex::frame::{BlockSize, FrameInfo};

use super::codecs::{
    lz4_independent_with_block_checksums, lz4_with, skippable, xz_with, zstd_with, Codec, CODECS,
    SKIPPABLE_LZ4, SKIPPABLE_ZSTD, TAR_CODECS,
};
use super::corpus::{hard_links, named_tar, seeder, sparse, truncated_inside_entry, Seed};
use super::support::Tar;

const READS: &str = "reads";
const FAILED: &str = "read-failed";
const RATIO: &str = "archive-entry-ratio";
const TOTAL: &str = "archive-total-limit";
const MEMORY: &str = "archive-needs-memory";
const BOMB_BYTES: usize = 96 << 20;

fn leak(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}

fn stem(codec: Codec) -> &'static str {
    match codec {
        Codec::Zstd => "zstd",
        Codec::Xz => "xz",
        Codec::Bzip2 => "bzip2",
        Codec::Lz4 => "lz4",
    }
}

fn single_target(codec: Codec) -> &'static str {
    match codec {
        Codec::Zstd => "archive_zstd",
        Codec::Xz => "archive_xz",
        Codec::Bzip2 => "archive_bzip2",
        Codec::Lz4 => "archive_lz4",
    }
}

fn tar_target(codec: Codec) -> &'static str {
    match codec {
        Codec::Zstd => "archive_tarzst",
        Codec::Xz => "archive_tarxz",
        Codec::Bzip2 => "archive_tarbz2",
        Codec::Lz4 => unreachable!("lz4 has no tar filter"),
    }
}

fn csv() -> Vec<u8> {
    (0..120)
        .flat_map(|row| format!("row{row},{}\n", row * 37 % 101).into_bytes())
        .collect()
}

fn tiny() -> &'static [u8] {
    b"alpha,beta\n1,2\n"
}

fn tree_tar() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.entry("docs/", b'5', "")
        .file("docs/readme.txt", &b"hello archive\n".repeat(200))
        .file("data.csv", &csv())
        .file("stored.bin", &(0..=255).collect::<Vec<u8>>())
        .entry("link", b'2', "docs/readme.txt");
    tar.finish()
}

fn small_tar() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("a.txt", tiny());
    tar.finish()
}

fn bad_checksum_tar() -> Vec<u8> {
    let mut bytes = tree_tar();
    bytes[0] ^= 0x55;
    bytes
}

fn cut_inside_header_tar() -> Vec<u8> {
    let mut bytes = tree_tar();
    bytes.truncate(700);
    bytes
}

fn zeros(codec: Codec, tar: bool) -> &'static Vec<u8> {
    static CELLS: [OnceLock<Vec<u8>>; 8] = [const { OnceLock::new() }; 8];
    let index = CODECS.iter().position(|own| *own == codec).unwrap() * 2 + usize::from(tar);
    CELLS[index].get_or_init(|| {
        let body = if tar {
            let mut tar = Tar::default();
            tar.file("zeros.bin", &vec![0_u8; BOMB_BYTES]);
            tar.finish()
        } else {
            vec![0_u8; BOMB_BYTES]
        };
        codec.encode_at(1, &body)
    })
}

fn damaged(valid: &[u8]) -> [(&'static str, &'static str, Vec<u8>); 5] {
    let mut flipped = valid.to_vec();
    flipped[0] ^= 0xff;
    let mut middle = valid.to_vec();
    let at = middle.len() / 2;
    middle[at] ^= 0x55;
    let mut garbage = valid.to_vec();
    garbage.extend_from_slice(b"trailing bytes that are no frame");
    [
        ("cut_in_half", FAILED, valid[..valid.len() / 2].to_vec()),
        (
            "cut_one_byte_short",
            FAILED,
            valid[..valid.len() - 1].to_vec(),
        ),
        ("first_byte_flipped", FAILED, flipped),
        ("middle_byte_flipped", FAILED, middle),
        ("garbage_after", FAILED, garbage),
    ]
}

fn single_seeds(codec: Codec) -> Vec<Seed> {
    let name = stem(codec);
    let seed = seeder(single_target(codec), codec.extension());
    let body = csv();
    let valid = codec.encode(&body);
    let unit = if matches!(codec, Codec::Xz | Codec::Bzip2) {
        "streams"
    } else {
        "frames"
    };
    let mut seeds = vec![
        seed(leak(format!("{name}_valid")), READS, codec.encode(tiny())),
        seed(
            leak(format!("{name}_two_{unit}")),
            READS,
            codec.joined(&[&body[..300], &body[300..]]),
        ),
        seed(
            "three_joined",
            READS,
            codec.joined(&[&body[..100], &body[100..700], &body[700..]]),
        ),
        seed("empty_input", READS, codec.encode(b"")),
        seed("only_signature", FAILED, codec.signature().to_vec()),
    ];
    for (label, expect, bytes) in damaged(&valid) {
        seeds.push(seed(label, expect, bytes));
    }
    match codec {
        Codec::Zstd => {
            let mut cut = codec.encode(tiny());
            cut.truncate(24);
            let mut trailing = codec.encode(tiny());
            trailing.extend_from_slice(b"8 bytes!");
            let mut needs_dictionary = vec![0x28, 0xB5, 0x2F, 0xFD, 0x01, 0x58, 0x2A];
            needs_dictionary.extend([0x01, 0x00, 0x00, 0x00]);
            let mut window_bomb = vec![0x28, 0xB5, 0x2F, 0xFD, 0x00, 0xF8];
            window_bomb.extend([0; 16]);
            let mut overlong = SKIPPABLE_ZSTD.to_le_bytes().to_vec();
            overlong.extend(u32::MAX.to_le_bytes());
            overlong.extend(b"short");
            let mut leading = skippable(SKIPPABLE_ZSTD, b"meta");
            leading.extend(codec.encode(tiny()));
            seeds.extend([
                seed("level_1", READS, codec.encode_at(1, &body)),
                seed("level_19", READS, codec.encode_at(19, &body)),
                seed("level_nocheck", READS, zstd_with(3, false, &body)),
                seed("zstd_skippable", READS, leading),
                seed("zstd_skippable_overlong", FAILED, overlong),
                seed("zstd_needs_dictionary", FAILED, needs_dictionary),
                seed("zstd_window_bomb", MEMORY, window_bomb),
                seed("zstd_trailing_garbage", FAILED, trailing),
                seed("zstd_truncated", FAILED, cut),
                seed("ratio_beyond_ceiling", RATIO, zeros(codec, false).clone()),
            ]);
        }
        Codec::Xz => {
            let mut bomb = codec.encode(tiny());
            assert_eq!(bomb[12..17], [0x02, 0x00, 0x21, 0x01, 0x16]);
            bomb[16] = 0x28;
            let mut padded = codec.encode(tiny());
            padded.extend([0; 4]);
            seeds.extend([
                seed("level_0", READS, codec.encode_at(0, &body)),
                seed("level_9", READS, codec.encode_at(9, &body)),
                seed("level_crc32", READS, xz_with(6, Check::Crc32, &body)),
                seed("level_sha256", READS, xz_with(6, Check::Sha256, &body)),
                seed("xz_dictionary_bomb", MEMORY, bomb),
                seed("stream_padding", READS, padded),
                seed("ratio_beyond_ceiling", RATIO, zeros(codec, false).clone()),
            ]);
        }
        Codec::Bzip2 => {
            seeds.extend([
                seed("level_1", READS, codec.encode_at(1, &body)),
                seed("level_9", READS, codec.encode_at(9, &body)),
                seed("ratio_beyond_ceiling", RATIO, zeros(codec, false).clone()),
            ]);
        }
        Codec::Lz4 => {
            let mut overlong = SKIPPABLE_LZ4.to_le_bytes().to_vec();
            overlong.extend(u32::MAX.to_le_bytes());
            overlong.extend(b"short");
            seeds.extend([
                seed(
                    "level_block_checksums",
                    READS,
                    lz4_with(FrameInfo::new().block_checksums(true), &body),
                ),
                seed(
                    "level_independent_blocks",
                    READS,
                    lz4_independent_with_block_checksums(&body),
                ),
                seed(
                    "content_size_declared",
                    READS,
                    lz4_with(
                        FrameInfo::new().content_size(Some(body.len() as u64)),
                        &body,
                    ),
                ),
                seed(
                    "block_size_four_mebibytes",
                    READS,
                    lz4_with(FrameInfo::new().block_size(BlockSize::Max4MB), &body),
                ),
                seed("lz4_skippable_overlong", FAILED, overlong),
            ]);
        }
    }
    seeds
}

fn tar_seeds(codec: Codec) -> Vec<Seed> {
    let extension = codec.tar_extension().unwrap();
    let seed = seeder(tar_target(codec), extension);
    let tree = tree_tar();
    let valid = codec.encode(&tree);
    let name = extension.replace('.', "_");
    let mut seeds = vec![
        seed(
            leak(format!("{name}_valid")),
            READS,
            codec.encode(&small_tar()),
        ),
        seed("tree", READS, valid.clone()),
        seed(
            "two_streams",
            READS,
            codec.joined(&[&tree[..1024], &tree[1024..]]),
        ),
        seed("empty_tar", READS, codec.encode(&Tar::default().finish())),
        seed(
            "valid_hard_links",
            READS,
            codec.encode(&hard_links(b"body", 50)),
        ),
        seed(
            "not_a_tar",
            FAILED,
            codec.encode(b"plain text, not an archive"),
        ),
        seed("only_signature", FAILED, codec.signature().to_vec()),
        seed(
            "tar_bad_header_checksum",
            FAILED,
            codec.encode(&bad_checksum_tar()),
        ),
        seed(
            "tar_cut_inside_body",
            FAILED,
            codec.encode(&truncated_inside_entry()),
        ),
        seed(
            "tar_cut_inside_header",
            FAILED,
            codec.encode(&cut_inside_header_tar()),
        ),
        seed(
            "traversal_name",
            "archive-name-parent",
            codec.encode(&named_tar(&[b"ok", b"a/../../b"])),
        ),
        seed("sparse_type", FAILED, codec.encode(&sparse())),
        seed("bomb_beyond_total_limit", TOTAL, zeros(codec, true).clone()),
    ];
    for (label, expect, bytes) in damaged(&valid) {
        seeds.push(seed(label, expect, bytes));
    }
    seeds
}

pub fn seeds() -> Vec<Seed> {
    let mut seeds = Vec::new();
    for codec in CODECS {
        seeds.extend(single_seeds(codec));
    }
    for codec in TAR_CODECS {
        seeds.extend(tar_seeds(codec));
    }
    seeds
}
