use super::super::direct::{working_bits_per_pixel, working_bytes_of, Direct};

fn interleaved(samples: u16, keep: usize, cmyk: bool) -> Direct {
    Direct::Interleaved {
        samples,
        keep,
        cmyk,
        associated: false,
    }
}

fn spare_float(samples: u16, keep: usize) -> Direct {
    Direct::SpareFloat {
        samples,
        keep,
        associated: keep == 4,
    }
}

fn float(samples: u16, associated: bool) -> Direct {
    Direct::Float {
        samples,
        associated,
    }
}

fn palette(bits: u16) -> Direct {
    Direct::Palette { bits, map: vec![] }
}

fn grey_alpha(bits: u16, associated: bool) -> Direct {
    Direct::GreyAlpha { bits, associated }
}

#[test]
fn every_direct_layout_is_charged_what_the_decoder_holds_per_pixel() {
    let ycbcr = Direct::YCbCr {
        coefficients: [0.299, 0.587, 0.114],
        reference: [0., 255., 128., 255., 128., 255.],
    };
    let rows: Vec<(&str, Direct, u64, u64)> = vec![
        ("palette 1", palette(1), 8, 25),
        ("palette 4", palette(4), 8, 28),
        ("palette 8", palette(8), 8, 32),
        ("palette 16", palette(16), 16, 40),
        ("grey 2", Direct::PackedGrey { bits: 2 }, 2, 10),
        ("grey 4", Direct::PackedGrey { bits: 4 }, 4, 12),
        ("integer 8", Direct::IntegerGrey, 8, 16),
        ("integer 16", Direct::IntegerGrey, 16, 32),
        ("integer 32", Direct::IntegerGrey, 32, 48),
        ("integer 64", Direct::IntegerGrey, 64, 80),
        ("grey alpha 8", grey_alpha(8, false), 8, 16),
        ("grey alpha 16", grey_alpha(16, true), 16, 32),
        ("float grey 16", float(1, false), 16, 128),
        ("float grey 32", float(1, false), 32, 128),
        ("float grey 64", float(1, false), 64, 128),
        ("float rgb 16", float(3, false), 16, 144),
        ("float rgb 32", float(3, false), 32, 96),
        ("float rgb 64", float(3, false), 64, 288),
        ("float rgba 16", float(4, false), 16, 192),
        ("float rgba 32", float(4, true), 32, 128),
        ("float rgba 64", float(4, false), 64, 384),
        ("spare float 16", spare_float(4, 3), 16, 144),
        ("spare float 32", spare_float(4, 3), 32, 224),
        ("spare float 64", spare_float(4, 3), 64, 448),
        ("spare float 32 two", spare_float(5, 3), 32, 256),
        ("alpha and spare float 16", spare_float(5, 4), 16, 192),
        ("alpha and spare float 32", spare_float(5, 4), 32, 288),
        ("alpha and spare float 64", spare_float(5, 4), 64, 576),
        (
            "associated 8",
            Direct::AssociatedRgba { planar: false },
            8,
            32,
        ),
        (
            "associated 16",
            Direct::AssociatedRgba { planar: false },
            16,
            64,
        ),
        (
            "associated planar 8",
            Direct::AssociatedRgba { planar: true },
            8,
            64,
        ),
        (
            "associated planar 16",
            Direct::AssociatedRgba { planar: true },
            16,
            128,
        ),
        ("rgb spare 8", interleaved(4, 3, false), 8, 56),
        ("rgba spare 8", interleaved(5, 4, false), 8, 72),
        ("rgba spare 16", interleaved(5, 4, false), 16, 144),
        ("cmyk spare 8", interleaved(5, 4, true), 8, 64),
        ("cmyk spare 16", interleaved(5, 4, true), 16, 128),
        ("ycbcr", ycbcr, 8, 48),
        ("refused", Direct::Refused(String::new()), 8, 0),
    ];
    for (name, layout, bits, expected) in rows {
        assert_eq!(working_bits_per_pixel(&layout, bits), expected, "{name}");
    }
}

#[test]
fn the_charge_in_bytes_rounds_a_partial_byte_up() {
    let palette = palette(1);
    assert_eq!(working_bytes_of(3, 3, &palette, 1), 29);
    assert_eq!(working_bytes_of(1, 1, &palette, 1), 4);
    assert_eq!(working_bytes_of(0, 9, &palette, 1), 0);
}
