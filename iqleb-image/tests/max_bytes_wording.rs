use iqleb_image::ImageError;

fn refusal(limit: u64) -> String {
    ImageError::MaxBytesUnattainable {
        limit,
        width: 1000,
        height: 800,
    }
    .to_string()
}

fn sentence(limit: &str) -> String {
    format!("Can't fit 1000×800 px within {limit}: even quality 1 gives a larger JPEG. Iqleb doesn't resize or crop to meet a size, so raise the limit.")
}

#[test]
fn the_limit_is_counted_with_a_singular_noun_and_thousands_separators() {
    for (limit, written) in [
        (1, "1 byte"),
        (2, "2 bytes"),
        (999, "999 bytes"),
        (1_000, "1,000 bytes"),
        (5_000, "5,000 bytes"),
        (20_000, "20,000 bytes"),
        (1_000_000_000, "1,000,000,000 bytes"),
        (u64::MAX, "18,446,744,073,709,551,615 bytes"),
    ] {
        assert_eq!(refusal(limit), sentence(written));
    }
}
