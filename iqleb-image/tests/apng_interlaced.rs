#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;

use std::path::Path;

use animation_fixtures::{png_chunk as chunk, zlib_stored};
use iqleb_image::{decode_frame, decode_frames, frame_count};

const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

#[derive(Clone, Copy)]
enum Colour {
    Rgba,
    Rgba16,
    Palette,
}

#[derive(Clone, Copy)]
struct Frame {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    dispose: u8,
    blend: u8,
}

fn pixel(colour: Colour, index: usize, x: usize, y: usize) -> Vec<u8> {
    let (x, y, i) = (x as u32, y as u32, index as u32);
    match colour {
        Colour::Rgba => vec![
            (x * 29 + i * 50) as u8,
            (y * 31 + 7) as u8,
            (x * 3 + y * 5 + i * 90) as u8,
            if (x + y + i) % 3 == 0 { 128 } else { 255 },
        ],
        Colour::Rgba16 => pixel(Colour::Rgba, index, x as usize, y as usize)
            .into_iter()
            .flat_map(|high| [high, high ^ 0x5A])
            .collect(),
        Colour::Palette => vec![((x * 3 + y * 5 + i) % 16) as u8],
    }
}

fn image_data(colour: Colour, index: usize, width: u32, height: u32, interlaced: bool) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let passes = if interlaced {
        ADAM7.to_vec()
    } else {
        vec![(0, 0, 1, 1)]
    };
    let mut raw = Vec::new();
    for (x0, y0, dx, dy) in passes {
        let columns: Vec<usize> = (x0..width).step_by(dx).collect();
        if columns.is_empty() {
            continue;
        }
        for y in (y0..height).step_by(dy) {
            raw.push(0);
            for &x in &columns {
                raw.extend(pixel(colour, index, x, y));
            }
        }
    }
    zlib_stored(&raw)
}

fn apng(colour: Colour, width: u32, height: u32, frames: &[Frame], interlaced: bool) -> Vec<u8> {
    let (depth, depth_colour, palette) = match colour {
        Colour::Rgba => (8, 6, Vec::new()),
        Colour::Rgba16 => (16, 6, Vec::new()),
        Colour::Palette => (
            8,
            3,
            (0..16u8)
                .flat_map(|i| [i * 16, 255 - i * 9, i * 5])
                .collect(),
        ),
    };
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let header = [
        width.to_be_bytes().to_vec(),
        height.to_be_bytes().to_vec(),
        vec![depth, depth_colour, 0, 0, u8::from(interlaced)],
    ]
    .concat();
    out.extend(chunk(b"IHDR", &header));
    if !palette.is_empty() {
        out.extend(chunk(b"PLTE", &palette));
        out.extend(chunk(b"tRNS", &[255, 200, 100, 0, 255]));
    }
    out.extend(chunk(
        b"acTL",
        &[(frames.len() as u32).to_be_bytes(), 0u32.to_be_bytes()].concat(),
    ));
    let mut sequence = 0u32;
    for (index, frame) in frames.iter().enumerate() {
        let control = [
            sequence.to_be_bytes().to_vec(),
            frame.width.to_be_bytes().to_vec(),
            frame.height.to_be_bytes().to_vec(),
            frame.x.to_be_bytes().to_vec(),
            frame.y.to_be_bytes().to_vec(),
            vec![0, 10, 0, 100, frame.dispose, frame.blend],
        ]
        .concat();
        sequence += 1;
        out.extend(chunk(b"fcTL", &control));
        let data = image_data(colour, index, frame.width, frame.height, interlaced);
        if index == 0 {
            out.extend(chunk(b"IDAT", &data));
        } else {
            out.extend(chunk(
                b"fdAT",
                &[&sequence.to_be_bytes()[..], &data].concat(),
            ));
            sequence += 1;
        }
    }
    out.extend(chunk(b"IEND", &[]));
    out
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn rendered(path: &Path) -> Vec<(u32, u32, Vec<u8>)> {
    let mut frames = Vec::new();
    decode_frames(path, |frame| {
        frames.push(frame.unwrap().to_rgba8());
        true
    })
    .unwrap();
    frames
}

fn full(width: u32, height: u32) -> Frame {
    Frame {
        x: 0,
        y: 0,
        width,
        height,
        dispose: 0,
        blend: 0,
    }
}

fn rectangles(width: u32, height: u32) -> Vec<(u32, u32, u32, u32)> {
    let mut found = vec![
        (
            width / 3,
            height / 4,
            (width - width / 3).max(2) / 2,
            (height - height / 4).max(2) / 2,
        ),
        (width - 1, height - 1, 1, 1),
        (0, height / 2, width, height - height / 2),
        (width / 2, 0, width - width / 2, 1),
    ];
    for rectangle in &mut found {
        rectangle.2 = rectangle.2.clamp(1, width - rectangle.0);
        rectangle.3 = rectangle.3.clamp(1, height - rectangle.1);
    }
    found
}

fn assert_matches_plain(colour: Colour, width: u32, height: u32, frames: &[Frame]) {
    let dir = tempfile::tempdir().unwrap();
    let plain = write(
        dir.path(),
        "plain.png",
        &apng(colour, width, height, frames, false),
    );
    let interlaced = write(
        dir.path(),
        "interlaced.png",
        &apng(colour, width, height, frames, true),
    );
    assert_eq!(frame_count(&interlaced).unwrap(), frames.len());
    assert_eq!(
        rendered(&interlaced),
        rendered(&plain),
        "{width}x{height} {:?}",
        frames
            .iter()
            .map(|f| (f.x, f.y, f.width, f.height, f.dispose, f.blend))
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_issue_example_frame_matches_the_plain_file() {
    let frames = [
        full(16, 16),
        Frame {
            x: 4,
            y: 4,
            width: 8,
            height: 8,
            ..full(8, 8)
        },
    ];
    let dir = tempfile::tempdir().unwrap();
    let plain = write(
        dir.path(),
        "plain.png",
        &apng(Colour::Rgba, 16, 16, &frames, false),
    );
    let interlaced = write(
        dir.path(),
        "interlaced.png",
        &apng(Colour::Rgba, 16, 16, &frames, true),
    );
    let expected = decode_frame(&plain, 1).unwrap().to_rgba8();
    assert_eq!(decode_frame(&interlaced, 1).unwrap().to_rgba8(), expected);
}

#[test]
fn interlaced_sub_rectangle_frames_match_the_plain_file_for_every_canvas_size() {
    for colour in [Colour::Rgba, Colour::Palette] {
        for size in 1..=40 {
            for (width, height) in [(size, size), (size, 41 - size)] {
                for (x, y, rw, rh) in rectangles(width, height) {
                    for dispose in 0..=2 {
                        for blend in 0..=1 {
                            let frames = [
                                full(width, height),
                                Frame {
                                    x,
                                    y,
                                    width: rw,
                                    height: rh,
                                    dispose,
                                    blend,
                                },
                                Frame {
                                    x: 0,
                                    y: 0,
                                    width: 1,
                                    height: 1,
                                    dispose: 2 - dispose,
                                    blend: 1 - blend,
                                },
                            ];
                            assert_matches_plain(colour, width, height, &frames);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn interlaced_full_canvas_frames_match_the_plain_file() {
    for colour in [Colour::Rgba, Colour::Palette] {
        for size in [1, 2, 5, 8, 9, 17, 40] {
            let frames = [full(size, size), full(size, size), full(size, size)];
            assert_matches_plain(colour, size, size, &frames);
        }
    }
}

#[test]
fn a_16_bit_apng_larger_than_one_read_buffer_matches_its_8_bit_twin() {
    for size in [30, 33, 37, 40] {
        let frames = [
            full(size, size),
            Frame {
                x: 3,
                y: 2,
                width: size - 5,
                height: size - 4,
                dispose: 1,
                blend: 1,
            },
            Frame {
                x: 0,
                y: 0,
                width: size,
                height: 3,
                dispose: 0,
                blend: 0,
            },
        ];
        let dir = tempfile::tempdir().unwrap();
        let narrow = write(
            dir.path(),
            "narrow.png",
            &apng(Colour::Rgba, size, size, &frames, false),
        );
        let expected = rendered(&narrow);
        for interlaced in [false, true] {
            let wide = write(
                dir.path(),
                "wide.png",
                &apng(Colour::Rgba16, size, size, &frames, interlaced),
            );
            assert_eq!(rendered(&wide), expected, "{size} interlaced={interlaced}");
        }
    }
}
