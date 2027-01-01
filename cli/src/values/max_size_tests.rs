use super::max_size;

const SUFFIXES: [(&str, u128); 13] = [
    ("", 1),
    ("b", 1),
    ("B", 1),
    ("KB", 1_000),
    ("kb", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
    ("KiB", 1 << 10),
    ("kib", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    (" KB", 1_000),
    (" GiB", 1 << 30),
];

const FORM: &str = "--max-size must be a whole number of bytes with an optional KB, MB, GB, KiB, MiB or GiB suffix";
const LARGEST: &str = "18,446,744,073,709,551,615 bytes";

fn oracle(raw: &str) -> Option<Result<u64, bool>> {
    let trimmed = raw.trim();
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    let (number, suffix) = trimmed.split_at(digits);
    let unit = SUFFIXES
        .iter()
        .find(|(candidate, _)| candidate.trim().eq_ignore_ascii_case(suffix.trim()))?
        .1;
    if number.is_empty() {
        return None;
    }
    let significant = number.trim_start_matches('0');
    if significant.len() > 20 {
        return Some(Err(true));
    }
    let total = significant.parse::<u128>().unwrap_or(0) * unit;
    match u64::try_from(total) {
        Ok(0) => Some(Err(false)),
        Ok(bytes) => Some(Ok(bytes)),
        Err(_) => Some(Err(true)),
    }
}

fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state >> 33
}

#[test]
fn a_well_formed_value_that_overflows_is_refused_as_too_large() {
    for raw in [
        "17179869184GiB",
        "99999999999999999999",
        "18446744073709551616",
        "18446744073709552KB",
    ] {
        let message = max_size(raw).unwrap_err();
        assert!(message.contains("too large"), "{message}");
        assert!(message.contains(LARGEST), "{message}");
        assert!(message.contains(&format!("'{raw}'")), "{message}");
        assert!(!message.contains(FORM), "{message}");
    }
}

#[test]
fn ill_formed_and_zero_values_keep_their_messages() {
    for raw in [
        "1k",
        "1.5KB",
        "0x10",
        "",
        "KB",
        "-1",
        "1 2",
        "99999999999999999999x",
    ] {
        let message = max_size(raw).unwrap_err();
        assert_eq!(message, format!("{FORM} (got '{raw}')."));
    }
    for raw in ["0", "0KB", "00000000000000000000000000GiB"] {
        assert_eq!(
            max_size(raw).unwrap_err(),
            "--max-size must be at least 1 byte."
        );
    }
}

#[test]
fn values_at_the_u64_boundary_keep_their_meaning_for_every_suffix() {
    for (suffix, unit) in SUFFIXES {
        let unit = u128::from(u64::MAX).min(unit);
        let largest = u128::from(u64::MAX) / unit;
        for count in [largest.saturating_sub(1), largest, largest + 1, largest + 2] {
            if count == 0 {
                continue;
            }
            let raw = format!("{count}{suffix}");
            let fits = count * unit <= u128::from(u64::MAX);
            match max_size(&raw) {
                Ok(bytes) => assert!(fits && u128::from(bytes) == count * unit, "{raw}"),
                Err(message) => assert!(!fits && message.contains("too large"), "{raw}: {message}"),
            }
        }
    }
    assert_eq!(max_size("18446744073709551615"), Ok(u64::MAX));
    assert_eq!(max_size("1GiB"), Ok(1 << 30));
    assert_eq!(max_size(" 5 kb "), Ok(5_000));
}

#[test]
fn random_strings_never_panic_and_agree_with_the_reference() {
    let mut state = 0x2651_u64;
    let alphabet: Vec<char> = "0123456789 kKmMgGiIbB.x-".chars().collect();
    for round in 0..1_000 {
        let length = (next(&mut state) % 30) as usize;
        let mut raw = String::new();
        for _ in 0..length {
            raw.push(alphabet[(next(&mut state) % alphabet.len() as u64) as usize]);
        }
        if round % 2 == 0 {
            let digits = 1 + next(&mut state) % 25;
            let number: String = (0..digits)
                .map(|_| char::from(b'0' + (next(&mut state) % 10) as u8))
                .collect();
            let (suffix, _) = SUFFIXES[(next(&mut state) % SUFFIXES.len() as u64) as usize];
            raw = format!("{number}{suffix}");
        }
        let result = max_size(&raw);
        match oracle(&raw) {
            Some(Ok(bytes)) => assert_eq!(result, Ok(bytes), "{raw}"),
            Some(Err(true)) => assert!(result.unwrap_err().contains("too large"), "{raw}"),
            Some(Err(false)) => assert!(result.unwrap_err().contains("at least 1 byte"), "{raw}"),
            None => assert!(result.unwrap_err().contains(FORM), "{raw}"),
        }
    }
}
