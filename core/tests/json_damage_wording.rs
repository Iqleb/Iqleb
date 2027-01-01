use crate::common::damage_sweep::sweep_flips_and_cuts;
use iqleb_core::OutputFormat;

fn objects() -> String {
    let mut rows = Vec::new();
    for i in 0..12 {
        rows.push(format!(
            "{{\"id\":{i},\"name\":\"row {i}\",\"score\":{}.5,\"ok\":{}}}",
            i * 7,
            i % 2 == 0
        ));
    }
    rows.join(",\n")
}

fn json_array() -> Vec<u8> {
    format!("[{}]", objects()).into_bytes()
}

fn json_wrapped() -> Vec<u8> {
    format!("{{\"meta\":\"x\",\"data\":[{}]}}", objects()).into_bytes()
}

fn jsonl() -> Vec<u8> {
    objects().replace(",\n", "\n").into_bytes()
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_json_array_never_get_library_text() {
    sweep_flips_and_cuts(
        "json_damage_wording::seeded_byte_flips_and_cuts_of_a_small_json_array_never_get_library_text",
        "damaged.json",
        &json_array(),
        OutputFormat::Csv,
        true,
    );
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_wrapped_json_never_get_library_text() {
    sweep_flips_and_cuts(
        "json_damage_wording::seeded_byte_flips_and_cuts_of_a_small_wrapped_json_never_get_library_text",
        "damaged.json",
        &json_wrapped(),
        OutputFormat::Csv,
        true,
    );
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_jsonl_never_get_library_text() {
    sweep_flips_and_cuts(
        "json_damage_wording::seeded_byte_flips_and_cuts_of_a_small_jsonl_never_get_library_text",
        "damaged.jsonl",
        &jsonl(),
        OutputFormat::Csv,
        true,
    );
}
