use super::*;

#[test]
fn codec_parses_plain_names() {
    assert_eq!("snappy".parse::<Codec>().unwrap(), Codec::Snappy);
    assert_eq!("gzip".parse::<Codec>().unwrap(), Codec::Gzip);
    assert_eq!("lz4".parse::<Codec>().unwrap(), Codec::Lz4);
    assert_eq!("none".parse::<Codec>().unwrap(), Codec::None);
}

#[test]
fn bare_zstd_uses_the_fast_default_level() {
    assert_eq!(DEFAULT_ZSTD_LEVEL, 3);
    assert_eq!("zstd".parse::<Codec>().unwrap(), Codec::Zstd { level: 3 });
}

#[test]
fn zstd_with_level_parses_across_the_valid_range() {
    for level in MIN_ZSTD_LEVEL..=MAX_ZSTD_LEVEL {
        assert_eq!(
            format!("zstd:{level}").parse::<Codec>().unwrap(),
            Codec::Zstd { level }
        );
    }
}

#[test]
fn zstd_with_bad_level_is_rejected() {
    for bad in ["zstd:0", "zstd:23", "zstd:-1", "zstd:fast", "zstd:"] {
        assert!(matches!(
            bad.parse::<Codec>(),
            Err(IqlebError::InvalidZstdLevel { .. })
        ));
    }
}

#[test]
fn unknown_codec_is_rejected() {
    assert!(matches!(
        "brotli".parse::<Codec>(),
        Err(IqlebError::UnknownCodec { .. })
    ));
}

#[test]
fn codec_display_round_trips() {
    for codec in [
        Codec::Snappy,
        Codec::Zstd { level: 7 },
        Codec::Gzip,
        Codec::Lz4,
        Codec::None,
    ] {
        assert_eq!(codec.to_string().parse::<Codec>().unwrap(), codec);
    }
}
