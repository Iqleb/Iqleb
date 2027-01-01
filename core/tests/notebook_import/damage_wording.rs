use crate::common::damage_sweep::sweep_flips_and_cuts;
use iqleb_core::OutputFormat;
use serde_json::json;

fn notebook() -> Vec<u8> {
    let cells: Vec<_> = (0..3)
        .map(|i| {
            if i % 2 == 0 {
                json!({"cell_type": "markdown", "metadata": {}, "source": [format!("# heading {i}\n"), "text\n"]})
            } else {
                json!({"cell_type": "code", "metadata": {}, "execution_count": i, "source": ["print(1)\n"], "outputs": [{"output_type": "stream", "name": "stdout", "text": ["1\n"]}]})
            }
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "nbformat": 4, "nbformat_minor": 5, "metadata": {}, "cells": cells
    }))
    .unwrap()
    .into_bytes()
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_notebook_never_get_library_text() {
    sweep_flips_and_cuts(
        "notebook_import::damage_wording::seeded_byte_flips_and_cuts_of_a_small_notebook_never_get_library_text",
        "damaged.ipynb",
        &notebook(),
        OutputFormat::Markdown,
        true,
    );
}
