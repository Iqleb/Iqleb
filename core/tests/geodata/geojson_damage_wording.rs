use crate::common::damage_sweep::sweep_flips_and_cuts;
use iqleb_core::OutputFormat;

fn feature_collection() -> Vec<u8> {
    let features: Vec<String> = (0..6)
        .map(|i| {
            format!(
                "{{\"type\":\"Feature\",\"id\":{i},\"properties\":{{\"name\":\"p {i}\",\"rank\":{}.5,\"ok\":{}}},\"geometry\":{{\"type\":\"Point\",\"coordinates\":[{i}.25,{}.75]}}}}",
                i * 3,
                i % 2 == 0,
                i + 1
            )
        })
        .collect();
    format!(
        "{{\"type\":\"FeatureCollection\",\"features\":[\n{}\n]}}",
        features.join(",\n")
    )
    .into_bytes()
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_geojson_never_get_library_text() {
    sweep_flips_and_cuts(
        "geodata::geojson_damage_wording::seeded_byte_flips_and_cuts_of_a_small_geojson_never_get_library_text",
        "damaged.geojson",
        &feature_collection(),
        OutputFormat::Csv,
        false,
    );
}
