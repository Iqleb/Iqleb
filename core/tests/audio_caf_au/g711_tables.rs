use iqleb_core::audio::AuEncoding;
use iqleb_core::OutputFormat;

use super::support::*;

pub fn mulaw_level(code: u8) -> i16 {
    let inverted = !code;
    let mantissa = i32::from(inverted & 0x0F);
    let segment = u32::from((inverted >> 4) & 0x07);
    let magnitude = 4 * (((2 * mantissa + 33) << segment) - 33);
    (if inverted & 0x80 != 0 {
        -magnitude
    } else {
        magnitude
    }) as i16
}

pub fn alaw_level(code: u8) -> i16 {
    let plain = code ^ 0x55;
    let mantissa = i32::from(plain & 0x0F);
    let segment = u32::from((plain >> 4) & 0x07);
    let magnitude = if segment == 0 {
        (2 * mantissa + 1) * 8
    } else {
        ((2 * mantissa + 33) << (segment - 1)) * 8
    };
    (if plain & 0x80 != 0 {
        magnitude
    } else {
        -magnitude
    }) as i16
}

fn segment_of(value: i32, ends: &[i32; 8]) -> usize {
    ends.iter().position(|end| value <= *end).unwrap_or(8)
}

pub fn reference_mulaw(sample: i16) -> u8 {
    const ENDS: [i32; 8] = [0x3F, 0x7F, 0xFF, 0x1FF, 0x3FF, 0x7FF, 0xFFF, 0x1FFF];
    let mut level = i32::from(sample) >> 2;
    let mask = if level < 0 {
        level = -level;
        0x7F
    } else {
        0xFF
    };
    level = level.min(8159) + 0x21;
    match segment_of(level, &ENDS) {
        8 => 0x7F ^ mask,
        segment => ((segment << 4 | ((level >> (segment + 1)) & 0x0F) as usize) as u8) ^ mask,
    }
}

pub fn reference_alaw(sample: i16) -> u8 {
    const ENDS: [i32; 8] = [0x1F, 0x3F, 0x7F, 0xFF, 0x1FF, 0x3FF, 0x7FF, 0xFFF];
    let mut level = i32::from(sample) >> 3;
    let mask = if level >= 0 {
        0xD5
    } else {
        level = -level - 1;
        0x55
    };
    match segment_of(level, &ENDS) {
        8 => 0x7F ^ mask,
        segment => {
            let shift = if segment < 2 { 1 } else { segment };
            ((segment << 4 | ((level >> shift) & 0x0F) as usize) as u8) ^ mask
        }
    }
}

fn decoded(code: u32, codes: &[u8]) -> Vec<i16> {
    let wav = to_wav(&au_file(code, 8_000, 1, codes, &[]), "au").unwrap();
    wav.data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

fn every_sample() -> Vec<i16> {
    (i16::MIN..=i16::MAX).collect()
}

fn encoded(samples: &[i16], encoding: AuEncoding) -> Vec<u8> {
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    let wav = wav(8_000, 1, Depth::S16, &bytes);
    let (au, _) = convert_with(&wav, "wav", OutputFormat::Au, au_options(encoding)).unwrap();
    parse_au(&au).data
}

#[test]
fn every_mulaw_code_decodes_to_the_itu_level() {
    let codes: Vec<u8> = (0..=255).collect();
    let levels = decoded(AU_MULAW, &codes);
    for code in 0..=255_u8 {
        assert_eq!(levels[usize::from(code)], mulaw_level(code), "{code:#04x}");
    }
}

#[test]
fn every_alaw_code_decodes_to_the_itu_level() {
    let codes: Vec<u8> = (0..=255).collect();
    let levels = decoded(AU_ALAW, &codes);
    for code in 0..=255_u8 {
        assert_eq!(levels[usize::from(code)], alaw_level(code), "{code:#04x}");
    }
}

fn check_encoder(encoding: AuEncoding, level: fn(u8) -> i16) {
    let samples = every_sample();
    let codes = encoded(&samples, encoding);
    assert_eq!(codes.len(), samples.len());
    let mut levels: Vec<i32> = (0..=255_u8).map(|code| i32::from(level(code))).collect();
    levels.sort_unstable();
    levels.dedup();
    let mut previous = i32::MIN;
    for (sample, code) in samples.iter().zip(&codes) {
        let chosen = i32::from(level(*code));
        let (lowest, highest) = (levels[0], levels[levels.len() - 1]);
        if i32::from(*sample) <= lowest || i32::from(*sample) >= highest {
            let clipped = i32::from(*sample).clamp(lowest, highest);
            assert_eq!(chosen, clipped, "{sample} is beyond the extreme level");
        } else {
            let at = levels.partition_point(|candidate| *candidate < i32::from(*sample));
            let gap = levels[at] - levels[at - 1];
            assert!(
                (chosen - i32::from(*sample)).abs() <= gap,
                "{sample}: {chosen} is further than the level gap {gap}"
            );
        }
        assert!(chosen >= previous, "{sample}: {chosen} after {previous}");
        previous = chosen;
    }
}

#[test]
fn the_mulaw_encoder_gives_the_itu_reference_code_for_every_16_bit_sample() {
    let samples = every_sample();
    let codes = encoded(&samples, AuEncoding::MuLaw);
    for (sample, code) in samples.iter().zip(&codes) {
        assert_eq!(*code, reference_mulaw(*sample), "{sample}");
    }
}

#[test]
fn the_alaw_encoder_gives_the_itu_reference_code_for_every_16_bit_sample() {
    let samples = every_sample();
    let codes = encoded(&samples, AuEncoding::ALaw);
    for (sample, code) in samples.iter().zip(&codes) {
        assert_eq!(*code, reference_alaw(*sample), "{sample}");
    }
}

#[test]
fn the_mulaw_encoder_is_monotonic_and_within_one_level_for_every_16_bit_sample() {
    check_encoder(AuEncoding::MuLaw, mulaw_level);
}

#[test]
fn the_alaw_encoder_is_monotonic_and_within_one_level_for_every_16_bit_sample() {
    check_encoder(AuEncoding::ALaw, alaw_level);
}

#[test]
fn encoding_a_decoded_level_gives_back_its_code_except_for_negative_zero() {
    for (encoding, code, level) in [
        (AuEncoding::MuLaw, AU_MULAW, mulaw_level as fn(u8) -> i16),
        (AuEncoding::ALaw, AU_ALAW, alaw_level as fn(u8) -> i16),
    ] {
        let levels: Vec<i16> = (0..=255_u8).map(level).collect();
        let codes = encoded(&levels, encoding);
        for (index, code_back) in codes.iter().enumerate() {
            let same = decoded(code, &[*code_back])[0] == levels[index];
            assert!(
                same,
                "{encoding:?} code {index:#04x} came back as {code_back:#04x}"
            );
        }
    }
}
