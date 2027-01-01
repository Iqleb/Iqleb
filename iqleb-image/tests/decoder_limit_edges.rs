mod support {
    #[allow(dead_code)]
    pub mod animation_fixtures;
    pub mod declared_tiff;
    pub mod flat_bmp;
    pub mod flat_jpeg;
    pub mod flat_webp;
    pub mod zero_png;
}

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;

use iqleb_image::{
    decode_frame, decode_from_path, set_address_space_source, set_memory_budget_source, ColorType,
    DecodedImage, ImageError, ImageMemoryDetail,
};
use support::animation_fixtures::apng_with_disposals;
use support::declared_tiff::{declared_tiff, Declared};
use support::flat_bmp::write_flat_bmp;
use support::flat_jpeg::flat_jpeg;
use support::flat_webp::{flat_animation, flat_lossless, riff};
use support::zero_png::zero_png;

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
const OVERHEAD: u64 = 256 * MIB;

static SERIAL: Mutex<()> = Mutex::new(());
static BUDGET: AtomicU64 = AtomicU64::new(0);
static ADDRESS_SPACE: AtomicU64 = AtomicU64::new(0);

type Decoded = Result<DecodedImage, ImageError>;

fn limit(budget: u64, address_space: Option<u64>) {
    set_memory_budget_source(|| BUDGET.load(SeqCst));
    set_address_space_source(|| Some(ADDRESS_SPACE.load(SeqCst)).filter(|&space| space > 0));
    BUDGET.store(budget, SeqCst);
    ADDRESS_SPACE.store(address_space.unwrap_or(0), SeqCst);
}

fn refusal(name: &str, decoded: Decoded) -> (String, String) {
    let Err(ImageError::NeedsMemory {
        detail: ImageMemoryDetail::DecoderLimits {
            max_alloc, message, ..
        },
        ..
    }) = decoded
    else {
        panic!("{name} was not refused");
    };
    (max_alloc, message)
}

fn declared(width: u32, height: u32, bits: u16, samples: u16, rows_per_strip: u32) -> Decoded {
    let declared = Declared {
        width,
        height,
        bits,
        samples,
        rows_per_strip,
        byte_count: 16,
        ..Declared::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("declared.tif");
    std::fs::write(&path, declared_tiff(&declared, &[0; 16])).unwrap();
    decode_from_path(&path)
}

#[test]
fn an_image_charged_a_third_of_the_budget_converts_and_one_byte_more_is_refused_naming_it() {
    let _serial = SERIAL.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, bytes: Vec<u8>| std::fs::write(dir.path().join(name), bytes).unwrap();
    file("deep.png", zero_png(1000, 1000, 16, 6));
    file("flat.jpg", flat_jpeg(1000, 1000));
    file("still.webp", riff(&flat_lossless(1000, 1000, [0; 4])));
    write_flat_bmp(&dir.path().join("flat.bmp"), 2000, 1000, 24);
    file(
        "animated.png",
        apng_with_disposals(100, 100, &[([0, 0, 100, 100], 0, 0, [1, 2, 3, 255])]),
    );
    file(
        "animated.webp",
        flat_animation(1000, 100, &[[200, 40, 40, 255], [40, 200, 40, 255]]),
    );
    let still: fn(&Path) -> Decoded = |path| decode_from_path(path);
    let first: fn(&Path) -> Decoded = |path| decode_frame(path, 0);
    for (name, decode, size, charge, max_alloc, needed, megabytes) in [
        (
            "deep.png",
            still,
            (1000, 1000),
            12_266_667,
            "11.7 MiB",
            "11.7 MiB",
            36,
        ),
        (
            "flat.bmp",
            still,
            (2000, 1000),
            7_200_000,
            "6.9 MiB",
            "6.9 MiB",
            21,
        ),
        (
            "flat.jpg",
            still,
            (1000, 1000),
            3_900_000,
            "3.7 MiB",
            "3.7 MiB",
            12,
        ),
        (
            "still.webp",
            still,
            (1000, 1000),
            5_200_000,
            "5.0 MiB",
            "5.0 MiB",
            15,
        ),
        (
            "animated.png",
            first,
            (100, 100),
            200_000,
            "195.3 KiB",
            "0.2 MiB",
            1,
        ),
        (
            "animated.webp",
            first,
            (1000, 100),
            1_200_000,
            "1.1 MiB",
            "1.1 MiB",
            4,
        ),
    ] {
        let path = dir.path().join(name);
        limit(3 * charge, None);
        let image = decode(&path).unwrap();
        assert_eq!((image.width(), image.height()), size, "{name}");
        limit(3 * charge - 3, None);
        let expected = format!(
            "decoding it needs {needed} of working memory, above the {needed} limit; \
             IQLEB_MEMORY_BUDGET_MB={megabytes} or more would allow it"
        );
        assert_eq!(refusal(name, decode(&path)), (max_alloc.into(), expected));
    }
    let path = dir.path().join("flat.bmp");
    let budget = 3 * 7_200_000;
    limit(budget, Some(OVERHEAD + budget));
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (2000, 1000));
    assert_eq!(image.color_type(), ColorType::Rgb8);
    limit(budget, Some(OVERHEAD + budget - 3));
    assert_eq!(
        refusal("flat.bmp", decode_from_path(&path)).1,
        "decoding it needs 6.9 MiB of working memory, above the 6.9 MiB limit; \
         raising the address-space limit (ulimit -v) to 283238 KiB or more would allow it"
    );
}

#[test]
fn a_declared_page_is_refused_naming_each_limit_that_binds() {
    let _serial = SERIAL.lock().unwrap();
    let deep = [3000, 3000, 16, 3, 16];
    let wide = [14_000, 14_000, 8, 3, 14_000];
    for ([width, height, bits, samples, rows], budget, space, max_alloc, message) in [
        (
            deep,
            90 * MIB,
            None,
            "30.0 MiB",
            "decoding this page needs 51.5 MiB of working memory, above the 30.0 MiB limit; \
             IQLEB_MEMORY_BUDGET_MB=155 or more would allow it",
        ),
        (
            deep,
            90 * MIB,
            Some(300 * MIB),
            "14.7 MiB",
            "decoding this page needs 51.5 MiB of working memory, above the 14.7 MiB limit; \
             IQLEB_MEMORY_BUDGET_MB=155 together with an address-space limit (ulimit -v) of 420348 KiB or more would allow it",
        ),
        (
            wide,
            6 * GIB,
            Some(GIB),
            "256.0 MiB",
            "decoding this page needs 560.8 MiB of working memory, above the 256.0 MiB limit; \
             raising the address-space limit (ulimit -v) to 1984801 KiB or more would allow it",
        ),
    ] {
        limit(budget, space);
        let page = declared(width, height, bits as u16, samples as u16, rows);
        assert_eq!(refusal(message, page), (max_alloc.into(), message.into()));
    }
}

#[test]
fn a_page_at_the_address_space_limit_passes_it_and_one_pixel_row_more_does_not() {
    let _serial = SERIAL.lock().unwrap();
    limit(6 * GIB, Some(GIB));
    assert!(matches!(
        declared(16_384, 16_383, 8, 1, 16_383),
        Err(ImageError::InvalidImage { .. })
    ));
    assert!(matches!(
        declared(16_384, 16_384, 8, 1, 16_384),
        Err(ImageError::NeedsMemory { .. })
    ));
}
