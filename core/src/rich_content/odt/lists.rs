pub(super) const LAST_LIST_LEVEL: usize = 8;

pub(in crate::rich_content) fn format_number(number: u32, format: &str) -> String {
    match format {
        "a" => alphabetic(number, b'a'),
        "A" => alphabetic(number, b'A'),
        "i" => roman(number).to_ascii_lowercase(),
        "I" => roman(number),
        _ => number.to_string(),
    }
}

fn alphabetic(number: u32, first: u8) -> String {
    let mut remaining = number;
    let mut letters = Vec::new();
    while remaining > 0 {
        remaining -= 1;
        letters.push(first + (remaining % 26) as u8);
        remaining /= 26;
    }
    letters.reverse();
    String::from_utf8_lossy(&letters).into_owned()
}

fn roman(number: u32) -> String {
    if number == 0 || number > 3_999 {
        return number.to_string();
    }
    const NUMERALS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut remaining = number;
    let mut output = String::new();
    for (value, text) in NUMERALS {
        while remaining >= value {
            output.push_str(text);
            remaining -= value;
        }
    }
    output
}
