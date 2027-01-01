use iqleb_core::OutputFormat;

use super::ogg_support::*;
use super::support::*;

const REFUSAL: &str = "more decoding work in each packet";

#[derive(Clone, Copy)]
enum Floor {
    Lines,
    Curve { order: u64, map: u64 },
}

fn setup(channels: u8, floor: Floor, couplings: u64) -> Vec<u8> {
    let mut bits = BitWriter::default();
    bits.put(0, 8)
        .put(0x56_4342, 24)
        .put(1, 16)
        .put(2, 24)
        .put(0, 2)
        .put(0, 10)
        .put(0, 4);
    bits.put(0, 6).put(0, 16);
    bits.put(0, 6);
    match floor {
        Floor::Lines => {
            bits.put(1, 16).put(0, 5).put(0, 2).put(4, 4);
        }
        Floor::Curve { order, map } => {
            bits.put(0, 16)
                .put(order, 8)
                .put(44_100, 16)
                .put(map, 16)
                .put(6, 6)
                .put(100, 8)
                .put(0, 4)
                .put(0, 8);
        }
    }
    bits.put(0, 6)
        .put(1, 16)
        .put(0, 24)
        .put(0, 24)
        .put(0, 24)
        .put(0, 6)
        .put(0, 8)
        .put(0, 4);
    bits.put(0, 6).put(0, 16).put(0, 1);
    if couplings == 0 {
        bits.put(0, 1);
    } else {
        bits.put(1, 1).put(couplings - 1, 8);
        for _ in 0..couplings {
            if channels == 2 {
                bits.put(0, 1).put(1, 1);
            }
        }
    }
    bits.put(0, 2).put(0, 24);
    bits.put(0, 6).put(1, 1).put(0, 16).put(0, 16).put(0, 8);
    bits.put(1, 1);
    [b"\x05vorbis".as_slice(), &bits.finish()].concat()
}

fn stream(channels: u8, floor: Floor, couplings: u64) -> Vec<u8> {
    let headers = [
        ident(channels, 44_100),
        comment(&[]),
        setup(channels, floor, couplings),
    ];
    stream_of(&headers, &[&[0], &[0]], 1_024)
}

fn assert_converts(bytes: &[u8]) {
    let outcome = convert_bytes(bytes, "ogg", OutputFormat::Wav);
    outcome.result.expect("converted");
}

fn assert_too_much_work(bytes: &[u8]) {
    let outcome = convert_bytes(bytes, "ogg", OutputFormat::Wav);
    assert_refused(&outcome, "ogg");
    let error = outcome.result.unwrap_err();
    assert!(error.to_string().contains(REFUSAL), "{error}");
}

#[test]
fn a_setup_within_the_packet_allowance_converts() {
    assert_converts(&stream(2, Floor::Lines, 0));
    assert_converts(&stream(2, Floor::Lines, 1));
    assert_converts(&stream(2, Floor::Lines, 16));
    for channels in [1, 2] {
        let curve = Floor::Curve {
            order: 128,
            map: 1_024,
        };
        assert_converts(&stream(channels, curve, 0));
        let wide = Floor::Curve {
            order: 128,
            map: 8_192,
        };
        assert_converts(&stream(channels, wide, 0));
    }
}

#[test]
fn a_setup_beyond_the_packet_allowance_is_refused() {
    for couplings in [17, 8 * 17] {
        assert_too_much_work(&stream(2, Floor::Lines, couplings));
    }
    for channels in [1, 2] {
        for (order, map) in [(129, 1_024), (255, 8_192)] {
            assert_too_much_work(&stream(channels, Floor::Curve { order, map }, 0));
        }
    }
}

#[test]
fn the_setup_header_is_read_from_its_own_packet() {
    let mut first = ident(2, 44_100);
    let mut other = setup(2, Floor::Lines, 0);
    other.pop();
    first.extend(other);
    let headers = [first, comment(&[]), setup(2, Floor::Lines, 1)];
    assert_converts(&stream_of(&headers, &[&[0], &[0]], 1_024));
}
