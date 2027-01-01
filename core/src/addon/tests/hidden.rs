use super::{all, chunk, fixture, judge, place, replaced, sample};
use crate::format::{AddonValidator, InputFormat};

const ARCHIVE: &[u8] = b"PK\x03\x04 a file of another kind PK\x05\x06";

#[test]
fn data_around_the_file_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    for (validator, bytes) in all(folder.path()) {
        assert_eq!(judge(folder.path(), &bytes, validator), Ok(()));
        let mut hiding = vec![
            [ARCHIVE, &bytes].concat(),
            [&bytes, ARCHIVE].concat(),
            [&bytes[..], &[0; 600]].concat(),
        ];
        if validator != AddonValidator::Reader(InputFormat::Mp3) {
            hiding.push([&bytes[..], &bytes].concat());
        }
        for hidden in hiding {
            let result = judge(folder.path(), &hidden, validator);
            assert!(result.is_err(), "{validator:?}");
        }
    }
}

#[test]
fn a_picture_behind_the_picture_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let png = sample(folder.path(), InputFormat::Png);
    let start = place(&png, b"IDAT") - 4;
    let one_frame = chunk(b"acTL", &[1u32, 0].map(u32::to_be_bytes).concat());
    let png = [&png[..start], &one_frame, &png[start..]].concat();

    let mut webp = sample(folder.path(), InputFormat::Webp);
    webp.extend(b"ANMF\x02\0\0\0xx");
    let size = (webp.len() as u32 - 8).to_le_bytes();
    webp[4..8].copy_from_slice(&size);

    let mut tiff = sample(folder.path(), InputFormat::Tiff);
    let first = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
    let last = first + 2 + 12 * (usize::from(tiff[first]) - 1);
    tiff[last..last + 2].copy_from_slice(&330u16.to_le_bytes());

    for (format, bytes, reason) in [
        (InputFormat::Png, png, "animation"),
        (InputFormat::Webp, webp, "animation"),
        (InputFormat::Tiff, tiff, "second picture"),
    ] {
        let error = judge(folder.path(), &bytes, AddonValidator::Reader(format)).unwrap_err();
        assert!(error.contains(reason), "{format:?}: {error}");
    }
}

struct Tiff {
    bytes: Vec<u8>,
    big: bool,
}

type Field<'a> = (u16, u16, u32, &'a [u8]);

impl Tiff {
    fn new(big: bool) -> Self {
        let bytes = if big { *b"MM\0*" } else { *b"II*\0" }.to_vec();
        let mut tiff = Tiff { bytes, big };
        tiff.long(0);
        tiff
    }

    fn short(&mut self, value: u16) {
        let bytes = [value.to_le_bytes(), value.to_be_bytes()];
        self.bytes.extend(bytes[usize::from(self.big)]);
    }

    fn long(&mut self, value: u32) {
        let bytes = [value.to_le_bytes(), value.to_be_bytes()];
        self.bytes.extend(bytes[usize::from(self.big)]);
    }

    fn even(&mut self) -> u32 {
        if self.bytes.len() % 2 == 1 {
            self.bytes.push(0);
        }
        self.bytes.len() as u32
    }

    fn part(&mut self, bytes: &[u8]) -> u32 {
        let at = self.even();
        self.bytes.extend(bytes);
        at
    }

    fn directory(&mut self, fields: &[Field]) -> u32 {
        let mut placed = Vec::new();
        for (tag, kind, count, value) in fields {
            let far = value.len() > 4;
            let at = if far { self.part(value) } else { 0 };
            placed.push((*tag, *kind, *count, *value, far.then_some(at)));
        }
        let start = self.even();
        self.short(fields.len() as u16);
        for (tag, kind, count, value, at) in placed {
            self.short(tag);
            self.short(kind);
            self.long(count);
            match at {
                Some(at) => self.long(at),
                None => {
                    self.bytes.extend(value);
                    self.bytes.resize(self.bytes.len() + 4 - value.len(), 0);
                }
            }
        }
        self.long(0);
        start
    }

    fn number(&self, value: u32) -> [u8; 4] {
        [value.to_le_bytes(), value.to_be_bytes()][usize::from(self.big)]
    }

    fn picture(mut self, tiled: bool, more: &[Field]) -> Vec<u8> {
        let side = if tiled { 16 } else { 3 };
        let rows: Vec<u8> = (0..side * side).map(|n| n as u8).collect();
        let places: Vec<u32> = match tiled {
            true => vec![self.part(&rows)],
            false => rows.chunks(3).map(|row| self.part(row)).collect(),
        };
        let size = side * if tiled { side } else { 1 };
        let list = |tiff: &Self, all: &[u32]| {
            let each: Vec<_> = all.iter().map(|value| tiff.number(*value)).collect();
            each.concat()
        };
        let sizes = vec![size; places.len()];
        let count = places.len() as u32;
        let (places, sizes) = (list(&self, &places), list(&self, &sizes));
        let [side, one, eight] = [side, 1, 8].map(|value| self.number(value));
        let mut fields: Vec<Field> = vec![
            (256, 4, 1, &side),
            (257, 4, 1, &side),
            (258, 4, 1, &eight),
            (259, 4, 1, &one),
            (262, 4, 1, &one),
            (277, 4, 1, &one),
        ];
        fields.extend(match tiled {
            true => vec![
                (322, 4, 1, &side[..]),
                (323, 4, 1, &side),
                (324, 4, count, &places),
                (325, 4, count, &sizes),
            ],
            false => vec![
                (273, 4, count, &places[..]),
                (278, 4, 1, &one),
                (279, 4, count, &sizes),
            ],
        });
        fields.extend(more);
        fields.sort_by_key(|field| field.0);
        let first = self.directory(&fields);
        let first = self.number(first);
        self.bytes[4..8].copy_from_slice(&first);
        self.bytes
    }
}

fn judged(bytes: &[u8]) -> Result<(), String> {
    let folder = tempfile::tempdir().unwrap();
    judge(
        folder.path(),
        bytes,
        AddonValidator::Reader(InputFormat::Tiff),
    )
}

#[test]
fn a_tiff_may_have_strips_tiles_and_camera_details_in_both_byte_orders() {
    for big in [false, true] {
        for tiled in [false, true] {
            let plain = Tiff::new(big).picture(tiled, &[]);
            assert_eq!(judged(&plain), Ok(()));
            assert_eq!(judged(&[&plain[..], &[0, 0]].concat()), Ok(()));
            let mut tiff = Tiff::new(big);
            let version = tiff.directory(&[(1, 2, 4, b"R98\0")]);
            let version = tiff.number(version);
            let details = tiff.directory(&[
                (37500, 7, 9, b"some note"),
                (40965, 4, 1, &version),
                (42036, 129, 5, b"Lens\0"),
            ]);
            let details = tiff.number(details);
            let bytes = tiff.picture(tiled, &[(305, 2, 5, b"Mine\0"), (34665, 4, 1, &details)]);
            assert_eq!(judged(&bytes), Ok(()), "{big} {tiled}");
        }
    }
}

#[test]
fn bytes_that_no_part_of_a_tiff_uses_are_rejected() {
    for big in [false, true] {
        let whole = Tiff::new(big).picture(false, &[]);
        let mut between = Tiff::new(big);
        between.part(b"PK");
        let mut zeros = Tiff::new(big);
        zeros.part(&[0; 4]);
        let mut padding = Tiff::new(big).picture(false, &[]);
        assert_eq!(padding[11], 0);
        padding[11] = b'P';
        let free = Tiff::new(big).number(8);
        let named_as_free =
            Tiff::new(big).picture(false, &[(288, 4, 1, &free), (289, 4, 1, &free)]);
        assert_eq!(judged(&named_as_free), Ok(()));
        for (name, bytes) in [
            ("one byte at the end", [&whole[..], b"P"].concat()),
            (
                "a zero that leaves the end at an odd place",
                [&whole[..], &[0]].concat(),
            ),
            ("four zeros at the end", [&whole[..], &[0; 4]].concat()),
            ("between the parts", between.picture(false, &[])),
            ("zeros between the parts", zeros.picture(false, &[])),
            ("in the padding", padding),
            (
                "listed as free",
                [&named_as_free[..], b"PK\x03\x04"].concat(),
            ),
        ] {
            let error = judged(&bytes).expect_err(name);
            assert!(error.contains("no part of it uses"), "{name}: {error}");
        }
    }
}

#[test]
fn a_tiff_that_leads_its_check_astray_is_rejected() {
    let mut circle = Tiff::new(false);
    let own_place = circle.number(8);
    circle.directory(&[(34665, 4, 1, &own_place)]);
    let far = 0xffff_fff0u32.to_le_bytes();
    let many = u32::MAX;
    let mut behind = Tiff::new(false);
    let hidden = behind.part(ARCHIVE).to_le_bytes();
    let size = (ARCHIVE.len() as u32).to_le_bytes();
    let second = behind.directory(&[(273, 4, 1, &hidden), (279, 4, 1, &size)]);
    let second = second.to_le_bytes();
    let two = 2u32.to_le_bytes();
    for (name, bytes, reason) in [
        (
            "details that name themselves",
            circle.picture(false, &[(34665, 4, 1, &own_place)]),
            "too many directories",
        ),
        (
            "a long list of details",
            Tiff::new(false).picture(false, &[(34665, 4, 2, &[0; 8])]),
            "too many parts",
        ),
        (
            "a second picture among the details",
            behind.picture(false, &[(34665, 4, 1, &second)]),
            "no part of it uses",
        ),
        (
            "colors in separate planes",
            Tiff::new(false).picture(false, &[(284, 4, 1, &two)]),
            "separate planes",
        ),
        (
            "a value past the end",
            Tiff::new(false).picture(false, &[(305, 2, 16, &far)]),
            "past its end",
        ),
        (
            "a value of more bytes than a number holds",
            Tiff::new(false).picture(false, &[(305, 12, many, &own_place)]),
            "past its end",
        ),
        (
            "a kind nobody knows",
            Tiff::new(false).picture(false, &[(305, 99, 1, &own_place)]),
            "unknown kind",
        ),
        (
            "details at a broken number",
            Tiff::new(false).picture(false, &[(34665, 11, 1, &own_place)]),
            "not a whole number",
        ),
    ] {
        let error = judged(&bytes).expect_err(name);
        assert!(error.contains(reason), "{name}: {error}");
    }
}

#[test]
fn an_m4a_file_with_other_data_between_its_packets_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let aac = std::fs::read(fixture("m4a/aac-lc.m4a")).unwrap();
    let (sizes, chunks, runs) = (
        place(&aac, b"stsz"),
        place(&aac, b"stco"),
        place(&aac, b"stsc"),
    );
    let changed = |at: usize, value: u32| {
        let mut bytes = aac.clone();
        bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
        bytes
    };
    let first_size = u32::from_be_bytes(aac[sizes + 16..sizes + 20].try_into().unwrap());
    let free = [&aac[..], b"\0\0\0\x10freePK\x03\x04hide"].concat();
    for (name, bytes, reason) in [
        ("a shorter packet", changed(sizes + 16, first_size - 1), ""),
        ("an empty packet", changed(sizes + 16, 0), "is empty"),
        ("a chunk elsewhere", changed(chunks + 12, 4), "follow"),
        ("a packet less", changed(runs + 16, 1), ""),
        (
            "more packets than it lists",
            changed(sizes + 12, u32::MAX),
            "damaged",
        ),
        ("packets of one size", changed(sizes + 8, 1), ""),
        ("text in free space", free, "free space"),
        (
            "no decoder settings",
            replaced(&aac, b"esds", b"free"),
            "unexpected",
        ),
        (
            "a box in the header",
            replaced(&aac, b"mvhd", b"uuid"),
            "unexpected",
        ),
        (
            "a box in the track",
            replaced(&aac, b"tkhd", b"tref"),
            "unexpected",
        ),
        (
            "a box in the tables",
            replaced(&aac, b"stts", b"zzzz"),
            "unexpected",
        ),
    ] {
        let error = judge(folder.path(), &bytes, AddonValidator::AacInMp4).expect_err(name);
        assert!(error.contains(reason), "{name}: {error}");
    }
}

#[test]
fn sound_of_unknown_length_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let mut wav = sample(folder.path(), InputFormat::Wav);
    let data = place(&wav, b"data");
    wav[4..8].fill(0xff);
    wav[data + 4..data + 8].fill(0xff);
    let mut flac = sample(folder.path(), InputFormat::Flac);
    flac[21] &= 0xf0;
    flac[22..26].fill(0);
    for (format, bytes) in [(InputFormat::Wav, wav), (InputFormat::Flac, flac)] {
        let result = judge(folder.path(), &bytes, AddonValidator::Reader(format));
        assert!(result.is_err(), "{format:?}");
    }
}
