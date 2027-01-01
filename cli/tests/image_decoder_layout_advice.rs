use crate::common::stderr_of;
use crate::image_other_decoder_limits::convert_to;
use std::path::{Path, PathBuf};

#[path = "../../iqleb-image/tests/support/declared_tiff.rs"]
mod declared_tiff;

use declared_tiff::{declared_tiff, Declared};

struct Layout {
    name: &'static str,
    bits: u16,
    samples: u16,
    photometric: u16,
    format: u16,
    extras: &'static [u16],
    palette: bool,
    omit: &'static [u16],
    rows: u32,
    side: u32,
    needed: &'static str,
    advised: u64,
}

const fn layout(
    name: &'static str,
    (bits, samples, photometric, format): (u16, u16, u16, u16),
    extras: &'static [u16],
    side: u32,
    needed: &'static str,
    advised: u64,
) -> Layout {
    Layout {
        name,
        bits,
        samples,
        photometric,
        format,
        extras,
        palette: photometric == 3,
        omit: &[],
        rows: 0,
        side,
        needed,
        advised,
    }
}

const fn without(layout: Layout, omit: &'static [u16]) -> Layout {
    Layout { omit, ..layout }
}

const fn striped(layout: Layout, rows: u32) -> Layout {
    Layout { rows, ..layout }
}

const LAYOUTS: [Layout; 32] = [
    layout("bilevel", (1, 1, 1, 1), &[], 7000, "52.6", 158),
    layout("grey 2 bit", (2, 1, 1, 1), &[], 7000, "58.4", 176),
    layout("grey 16 bit", (16, 1, 1, 1), &[], 4500, "77.2", 232),
    layout("integer 32 bit", (32, 1, 1, 1), &[], 4500, "115.9", 348),
    layout("signed 64 bit", (64, 1, 1, 2), &[], 2500, "59.6", 179),
    layout("signed 8 bit", (8, 1, 1, 2), &[], 7000, "93.5", 281),
    layout("float grey 16", (16, 1, 1, 3), &[], 2500, "95.4", 287),
    layout("float grey 64", (64, 1, 1, 3), &[], 2500, "95.4", 287),
    layout("grey alpha 8", (8, 2, 1, 1), &[2], 7000, "93.5", 281),
    layout("grey alpha 16", (16, 2, 1, 1), &[2], 4500, "77.2", 232),
    layout("palette 1 bit", (1, 1, 3, 1), &[], 4500, "60.3", 182),
    layout("palette 16 bit", (16, 1, 3, 1), &[], 4500, "96.6", 290),
    layout("rgb 8", (8, 3, 2, 1), &[], 4500, "115.9", 348),
    layout("rgba 8", (8, 4, 2, 1), &[2], 4500, "154.5", 464),
    layout("rgba 8 associated", (8, 4, 2, 1), &[1], 4500, "77.2", 232),
    layout(
        "rgba 16 associated",
        (16, 4, 2, 1),
        &[1],
        4500,
        "154.5",
        464,
    ),
    layout("rgb float 16", (16, 3, 2, 3), &[], 2500, "107.3", 322),
    layout("rgb float 64", (64, 3, 2, 3), &[], 2500, "214.6", 644),
    layout(
        "rgba float 32 associated",
        (32, 4, 2, 3),
        &[1],
        2500,
        "95.4",
        287,
    ),
    layout(
        "rgb and spare float 32",
        (32, 4, 2, 3),
        &[0],
        2500,
        "166.9",
        501,
    ),
    layout("rgb and spare 8", (8, 4, 2, 1), &[0], 4500, "135.2", 406),
    layout(
        "rgba and spare 16",
        (16, 5, 2, 1),
        &[2, 0],
        2500,
        "107.3",
        322,
    ),
    layout("cmyk 8", (8, 4, 5, 1), &[], 4500, "154.5", 464),
    layout("cmyk and spare 16", (16, 5, 5, 1), &[0], 2500, "95.4", 287),
    without(
        layout(
            "palette 1 bit without BitsPerSample",
            (1, 1, 3, 1),
            &[],
            4500,
            "60.3",
            182,
        ),
        &[258],
    ),
    without(
        layout(
            "palette 8 bit without SamplesPerPixel",
            (8, 1, 3, 1),
            &[],
            4500,
            "77.2",
            232,
        ),
        &[277],
    ),
    without(
        layout(
            "palette 8 bit without SampleFormat",
            (8, 1, 3, 1),
            &[],
            4500,
            "77.2",
            232,
        ),
        &[339],
    ),
    without(
        layout(
            "rgb and spare 8 without PlanarConfiguration",
            (8, 4, 2, 1),
            &[0],
            4500,
            "135.2",
            406,
        ),
        &[284],
    ),
    without(
        layout(
            "rgb and spare 8 without Compression",
            (8, 4, 2, 1),
            &[0],
            4500,
            "135.2",
            406,
        ),
        &[259],
    ),
    without(
        layout(
            "rgba 8 declared without ExtraSamples",
            (8, 4, 2, 1),
            &[0],
            4500,
            "154.5",
            464,
        ),
        &[338],
    ),
    striped(
        layout(
            "rgb and spare 8 in 16-row strips",
            (8, 4, 2, 1),
            &[0],
            4500,
            "135.2",
            406,
        ),
        16,
    ),
    striped(
        without(
            layout(
                "rgb and spare 8 in 16-row strips without Compression",
                (8, 4, 2, 1),
                &[0],
                4500,
                "135.2",
                406,
            ),
            &[259],
        ),
        16,
    ),
];

fn write_layout(dir: &Path, layout: &Layout) -> PathBuf {
    let row_bytes =
        (u64::from(layout.side) * u64::from(layout.bits) * u64::from(layout.samples)).div_ceil(8);
    let rows = if layout.rows == 0 {
        layout.side
    } else {
        layout.rows
    };
    let total = row_bytes * u64::from(rows);
    let mut tags = vec![(339, vec![layout.format; layout.samples.into()])];
    if !layout.extras.is_empty() {
        tags.push((338, layout.extras.to_vec()));
    }
    if layout.palette {
        tags.push((320, vec![0; 3 << layout.bits]));
    }
    let declared = Declared {
        width: layout.side,
        height: layout.side,
        bits: layout.bits,
        samples: layout.samples,
        rows_per_strip: rows,
        byte_count: total as u32,
        photometric: Some(layout.photometric),
        tags,
        omit: layout.omit.to_vec(),
        ..Declared::default()
    };
    let header = declared_tiff(&declared, &[]);
    let path = dir.join(format!("{}.tif", layout.name.replace(' ', "_")));
    std::fs::write(&path, &header).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(header.len() as u64 + total).unwrap();
    path
}

fn check(layout: &Layout) {
    let dir = tempfile::tempdir().unwrap();
    let path = write_layout(dir.path(), layout);
    let refused = convert_to(&path, "150", "jpg");
    let message = stderr_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{}: {message}", layout.name);
    let sentence = format!(
        "needs {} MiB of working memory, above the 50.0 MiB limit; \
         IQLEB_MEMORY_BUDGET_MB={} or more would allow it",
        layout.needed, layout.advised
    );
    assert!(message.contains(&sentence), "{}: {message}", layout.name);
    let allowed = convert_to(&path, &layout.advised.to_string(), "jpg");
    assert!(
        allowed.status.success(),
        "{}: {}",
        layout.name,
        stderr_of(&allowed)
    );
    let one_short = convert_to(&path, &(layout.advised - 1).to_string(), "jpg");
    assert_eq!(
        one_short.status.code(),
        Some(1),
        "{}: {}",
        layout.name,
        stderr_of(&one_short)
    );
}

#[test]
fn the_advised_budget_converts_every_tiff_sample_layout_and_one_less_refuses() {
    std::thread::scope(|scope| {
        for chunk in LAYOUTS.chunks(6) {
            scope.spawn(move || chunk.iter().for_each(check));
        }
    });
}
