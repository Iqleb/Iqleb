#[path = "addons_opt_in.rs"]
mod addons_opt_in;
#[path = "binary_columns.rs"]
mod binary_columns;
#[path = "chart_sheets.rs"]
mod chart_sheets;
#[path = "common/mod.rs"]
mod common;
#[path = "convert_with.rs"]
mod convert_with;
#[path = "count_wording.rs"]
mod count_wording;
#[path = "cross_format.rs"]
mod cross_format;
#[path = "decimal_inspect_exact.rs"]
mod decimal_inspect_exact;
#[path = "decimal_wider_than_precision.rs"]
mod decimal_wider_than_precision;
#[path = "decimal_wider_than_precision_sources.rs"]
mod decimal_wider_than_precision_sources;
#[path = "declared_size_preflight.rs"]
mod declared_size_preflight;
#[path = "detail_name_phrases.rs"]
mod detail_name_phrases;
#[path = "diagnostic_reason_locales.rs"]
mod diagnostic_reason_locales;
#[path = "diagnostic_reasons_docx.rs"]
mod diagnostic_reasons_docx;
#[path = "diagnostic_reasons_epub.rs"]
mod diagnostic_reasons_epub;
#[path = "diagnostic_reasons_html.rs"]
mod diagnostic_reasons_html;
#[path = "diagnostic_reasons_mail.rs"]
mod diagnostic_reasons_mail;
#[path = "diagnostic_reasons_markdown.rs"]
mod diagnostic_reasons_markdown;
#[path = "diagnostic_reasons_markup.rs"]
mod diagnostic_reasons_markup;
#[path = "diagnostic_reasons_pdf.rs"]
mod diagnostic_reasons_pdf;
#[path = "diagnostic_reasons_text.rs"]
mod diagnostic_reasons_text;
#[path = "dialog_sheets.rs"]
mod dialog_sheets;
#[path = "duplicate_column_fields.rs"]
mod duplicate_column_fields;
#[path = "duplicate_field_names.rs"]
mod duplicate_field_names;
#[path = "edge_cases_dbf.rs"]
mod edge_cases_dbf;
#[path = "edge_cases_geojson.rs"]
mod edge_cases_geojson;
#[path = "edge_cases_geopackage.rs"]
mod edge_cases_geopackage;
#[path = "edge_cases_gpx.rs"]
mod edge_cases_gpx;
#[path = "edge_cases_ical.rs"]
mod edge_cases_ical;
#[path = "edge_cases_kmz.rs"]
mod edge_cases_kmz;
#[path = "edge_cases_shapefile.rs"]
mod edge_cases_shapefile;
#[path = "edge_cases_stata.rs"]
mod edge_cases_stata;
#[path = "edge_cases_xpt.rs"]
mod edge_cases_xpt;
#[path = "edge_paths.rs"]
mod edge_paths;
#[path = "empty_inputs.rs"]
mod empty_inputs;
#[path = "empty_string_loss.rs"]
mod empty_string_loss;
#[path = "error_cells.rs"]
mod error_cells;
#[path = "fidelity_loss.rs"]
mod fidelity_loss;
#[path = "fuzz_addons.rs"]
mod fuzz_addons;
#[path = "generated_datasets.rs"]
mod generated_datasets;
#[path = "generated_decimals.rs"]
mod generated_decimals;
#[path = "geodata/mod.rs"]
mod geodata;
#[path = "hidden_sheets.rs"]
mod hidden_sheets;
#[path = "image_thumbnail_frame.rs"]
mod image_thumbnail_frame;
#[path = "inspect_arrow_types.rs"]
mod inspect_arrow_types;
#[path = "inspect_batch_layout.rs"]
mod inspect_batch_layout;
#[path = "inspect_decimal_footer_exactness.rs"]
mod inspect_decimal_footer_exactness;
#[path = "inspect_float_footer_gap.rs"]
mod inspect_float_footer_gap;
#[path = "inspect_sample_cap.rs"]
mod inspect_sample_cap;
#[path = "inspect_sample_cell_memory.rs"]
mod inspect_sample_cell_memory;
#[path = "inspect_source_order.rs"]
mod inspect_source_order;
#[path = "inspect_stats.rs"]
mod inspect_stats;
#[path = "inspect_wide_parquet.rs"]
mod inspect_wide_parquet;
#[path = "intervals.rs"]
mod intervals;
#[path = "json_members_left_out.rs"]
mod json_members_left_out;
#[path = "library_example.rs"]
mod library_example;
#[path = "malformed_inputs.rs"]
mod malformed_inputs;
#[path = "map_key_collisions.rs"]
mod map_key_collisions;
#[path = "matrix_round_trips/mod.rs"]
mod matrix_round_trips;
#[path = "nested_timestamp_zone_after_2100.rs"]
mod nested_timestamp_zone_after_2100;
#[path = "note_column_list_bound.rs"]
mod note_column_list_bound;
#[path = "note_details.rs"]
mod note_details;
#[path = "note_late_column_bound.rs"]
mod note_late_column_bound;
#[path = "note_loss_classification.rs"]
mod note_loss_classification;
#[path = "ods_untyped_text.rs"]
mod ods_untyped_text;
#[path = "output_check.rs"]
mod output_check;
#[path = "output_funnel_refusal_tags.rs"]
mod output_funnel_refusal_tags;
#[path = "parallel_workers.rs"]
mod parallel_workers;
#[path = "parity.rs"]
mod parity;
#[path = "parquet_data_page_peak.rs"]
mod parquet_data_page_peak;
#[path = "parquet_declared_list_elements.rs"]
mod parquet_declared_list_elements;
#[path = "parquet_declared_value_memory.rs"]
mod parquet_declared_value_memory;
#[path = "parquet_dictionary_page_peak.rs"]
mod parquet_dictionary_page_peak;
#[path = "parquet_fixed_length_dictionary.rs"]
mod parquet_fixed_length_dictionary;
#[path = "people/mod.rs"]
mod people;
#[path = "pnm_output_name.rs"]
mod pnm_output_name;
#[path = "producer_interop.rs"]
mod producer_interop;
#[path = "read_refusal_tags.rs"]
mod read_refusal_tags;
#[path = "reader_funnel_refusal_tags.rs"]
mod reader_funnel_refusal_tags;
#[path = "reader_funnel_slice6_tags.rs"]
mod reader_funnel_slice6_tags;
#[path = "real_features.rs"]
mod real_features;
#[path = "roundtrip.rs"]
mod roundtrip;
#[path = "setting_names_in_messages.rs"]
mod setting_names_in_messages;
#[path = "sheet_chosen_note.rs"]
mod sheet_chosen_note;
#[path = "size_unit_wording.rs"]
mod size_unit_wording;
#[path = "spreadsheet_stored_values.rs"]
mod spreadsheet_stored_values;
#[path = "spreadsheet_zero_padding.rs"]
mod spreadsheet_zero_padding;
#[path = "sqlite_damaged_wording.rs"]
mod sqlite_damaged_wording;
#[path = "sqlite_refusal_tags.rs"]
mod sqlite_refusal_tags;
#[path = "sqlite_refusals.rs"]
mod sqlite_refusals;
#[path = "sqlite_schema_bounds.rs"]
mod sqlite_schema_bounds;
#[path = "sqlite_tables.rs"]
mod sqlite_tables;
#[path = "sqlite_truncated.rs"]
mod sqlite_truncated;
#[path = "sqlite_values.rs"]
mod sqlite_values;
#[path = "stata/mod.rs"]
mod stata;
#[path = "temporal_rendering/mod.rs"]
mod temporal_rendering;
#[path = "temporal_unit_range.rs"]
mod temporal_unit_range;
#[path = "test_registration.rs"]
mod test_registration;
#[path = "type_notes.rs"]
mod type_notes;
#[path = "unsigned_integers.rs"]
mod unsigned_integers;
#[path = "value_verification.rs"]
mod value_verification;
#[path = "verify.rs"]
mod verify;
#[path = "wide_parquet.rs"]
mod wide_parquet;
#[path = "xls_flipped_bytes.rs"]
mod xls_flipped_bytes;
#[path = "xls_workbook_name_length.rs"]
mod xls_workbook_name_length;
#[path = "xlsx_value_fidelity.rs"]
mod xlsx_value_fidelity;
#[path = "xpt/mod.rs"]
mod xpt;
#[path = "zero_column_inputs.rs"]
mod zero_column_inputs;
#[path = "zero_width_list.rs"]
mod zero_width_list;
