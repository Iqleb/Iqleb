#[path = "binary_under_text_name.rs"]
mod binary_under_text_name;
#[path = "blank_header_collision.rs"]
mod blank_header_collision;
#[path = "common/mod.rs"]
mod common;
#[path = "csv_column_types_stream.rs"]
mod csv_column_types_stream;
#[path = "csv_damaged_rows.rs"]
mod csv_damaged_rows;
#[path = "csv_date_datetime_mix.rs"]
mod csv_date_datetime_mix;
#[path = "csv_declared_fallback_line.rs"]
mod csv_declared_fallback_line;
#[path = "csv_declared_marker_notes.rs"]
mod csv_declared_marker_notes;
#[path = "csv_declared_type_refusals.rs"]
mod csv_declared_type_refusals;
#[path = "csv_detected_delimiter.rs"]
mod csv_detected_delimiter;
#[path = "csv_dialect.rs"]
mod csv_dialect;
#[path = "csv_digit_delimiter_set_aside.rs"]
mod csv_digit_delimiter_set_aside;
#[path = "csv_doubled_leading_bom.rs"]
mod csv_doubled_leading_bom;
#[path = "csv_field_count.rs"]
mod csv_field_count;
#[path = "csv_late_date_grammar.rs"]
mod csv_late_date_grammar;
#[path = "csv_late_marker_columns.rs"]
mod csv_late_marker_columns;
#[path = "csv_non_ascii_digits.rs"]
mod csv_non_ascii_digits;
#[path = "csv_number_grammar.rs"]
mod csv_number_grammar;
#[path = "csv_padded_numbers.rs"]
mod csv_padded_numbers;
#[path = "csv_padded_text_round_trip.rs"]
mod csv_padded_text_round_trip;
#[path = "csv_parse_refusal_tags.rs"]
mod csv_parse_refusal_tags;
#[path = "csv_quoted_padded.rs"]
mod csv_quoted_padded;
#[path = "csv_quoting.rs"]
mod csv_quoting;
#[path = "csv_ragged_file_line.rs"]
mod csv_ragged_file_line;
#[path = "csv_sample_refinement_rows.rs"]
mod csv_sample_refinement_rows;
#[path = "csv_sep_directive_round_trip.rs"]
mod csv_sep_directive_round_trip;
#[path = "csv_timestamp_minutes.rs"]
mod csv_timestamp_minutes;
#[path = "csv_timestamp_range.rs"]
mod csv_timestamp_range;
#[path = "csv_timestamp_zones.rs"]
mod csv_timestamp_zones;
#[path = "csv_txt_output_sniff_round_trip.rs"]
mod csv_txt_output_sniff_round_trip;
#[path = "delimited_float_range.rs"]
mod delimited_float_range;
#[path = "delimited_messy_corpus.rs"]
mod delimited_messy_corpus;
#[path = "delimited_output.rs"]
mod delimited_output;
#[path = "edge_cases_fixed_width.rs"]
mod edge_cases_fixed_width;
#[path = "edge_cases_html_tables.rs"]
mod edge_cases_html_tables;
#[path = "edge_cases_xml_records.rs"]
mod edge_cases_xml_records;
#[path = "empty_txt_document.rs"]
mod empty_txt_document;
#[path = "fixed_width_refusal_tag.rs"]
mod fixed_width_refusal_tag;
#[path = "fixed_width_sep_line.rs"]
mod fixed_width_sep_line;
#[path = "foreign_sentence_scan.rs"]
mod foreign_sentence_scan;
#[path = "foreign_site_refusal_tags.rs"]
mod foreign_site_refusal_tags;
#[path = "html_tables/mod.rs"]
mod html_tables;
#[path = "input_encoding.rs"]
mod input_encoding;
#[path = "input_encoding_ascii_looking_units.rs"]
mod input_encoding_ascii_looking_units;
#[path = "input_encoding_edges.rs"]
mod input_encoding_edges;
#[path = "input_encoding_mismatch.rs"]
mod input_encoding_mismatch;
#[path = "input_encoding_parallel.rs"]
mod input_encoding_parallel;
#[path = "input_encoding_scripts.rs"]
mod input_encoding_scripts;
#[path = "inspect_single_column_txt.rs"]
mod inspect_single_column_txt;
#[path = "json.rs"]
mod json;
#[path = "json_bomless_utf16_first_unit.rs"]
mod json_bomless_utf16_first_unit;
#[path = "json_comment_wording.rs"]
mod json_comment_wording;
#[path = "json_control_character_position.rs"]
mod json_control_character_position;
#[path = "json_cut_wording.rs"]
mod json_cut_wording;
#[path = "json_damage_wording.rs"]
mod json_damage_wording;
#[path = "json_depth.rs"]
mod json_depth;
#[path = "json_discovery.rs"]
mod json_discovery;
#[path = "json_duplicate_beside_overflow.rs"]
mod json_duplicate_beside_overflow;
#[path = "json_duplicate_keys.rs"]
mod json_duplicate_keys;
#[path = "json_edges.rs"]
mod json_edges;
#[path = "json_error_position_overflow.rs"]
mod json_error_position_overflow;
#[path = "json_field_limit_output.rs"]
mod json_field_limit_output;
#[path = "json_float_precision.rs"]
mod json_float_precision;
#[path = "json_framing.rs"]
mod json_framing;
#[path = "json_late_keys.rs"]
mod json_late_keys;
#[path = "json_lists_left_out.rs"]
mod json_lists_left_out;
#[path = "json_lone_surrogate.rs"]
mod json_lone_surrogate;
#[path = "json_member_bound.rs"]
mod json_member_bound;
#[path = "json_nested_list_memory.rs"]
mod json_nested_list_memory;
#[path = "json_non_finite.rs"]
mod json_non_finite;
#[path = "json_non_finite_floats.rs"]
mod json_non_finite_floats;
#[path = "json_number_text.rs"]
mod json_number_text;
#[path = "json_object_members.rs"]
mod json_object_members;
#[path = "json_parquet_record_bound.rs"]
mod json_parquet_record_bound;
#[path = "json_raw_newline_position.rs"]
mod json_raw_newline_position;
#[path = "json_record_limit_output.rs"]
mod json_record_limit_output;
#[path = "json_recursion_limit_wording.rs"]
mod json_recursion_limit_wording;
#[path = "json_refusal_tags.rs"]
mod json_refusal_tags;
#[path = "json_resource_limits.rs"]
mod json_resource_limits;
#[path = "json_schema_bytes_output.rs"]
mod json_schema_bytes_output;
#[path = "json_sparse_columns_note.rs"]
mod json_sparse_columns_note;
#[path = "json_streaming.rs"]
mod json_streaming;
#[path = "json_surrogate_pairs.rs"]
mod json_surrogate_pairs;
#[path = "json_wrapped.rs"]
mod json_wrapped;
#[path = "json_wrapper_error_position.rs"]
mod json_wrapper_error_position;
#[path = "json_wrapper_out_of_range.rs"]
mod json_wrapper_out_of_range;
#[path = "json_wrapper_tail.rs"]
mod json_wrapper_tail;
#[path = "json_writer_batches.rs"]
mod json_writer_batches;
#[path = "json_zero_rows.rs"]
mod json_zero_rows;
#[path = "jsonl_array_hint.rs"]
mod jsonl_array_hint;
#[path = "jsonl_cut_ends_early.rs"]
mod jsonl_cut_ends_early;
#[path = "jsonl_cut_wording.rs"]
mod jsonl_cut_wording;
#[path = "late_type_recovery.rs"]
mod late_type_recovery;
#[path = "mismatched_content_hints.rs"]
mod mismatched_content_hints;
#[path = "nested_json.rs"]
mod nested_json;
#[path = "nested_non_finite_text_outputs.rs"]
mod nested_non_finite_text_outputs;
#[path = "non_utf8_input.rs"]
mod non_utf8_input;
#[path = "plain_text_input.rs"]
mod plain_text_input;
#[path = "plain_text_memory.rs"]
mod plain_text_memory;
#[path = "plain_text_paragraphs.rs"]
mod plain_text_paragraphs;
#[path = "promotion.rs"]
mod promotion;
#[path = "psv.rs"]
mod psv;
#[path = "table_markdown.rs"]
mod table_markdown;
#[path = "tabularity.rs"]
mod tabularity;
#[path = "text_parallel_e2e/mod.rs"]
mod text_parallel_e2e;
#[path = "text_parallel_e2e_bom.rs"]
mod text_parallel_e2e_bom;
#[path = "text_parallel_e2e_delimited.rs"]
mod text_parallel_e2e_delimited;
#[path = "text_parallel_e2e_failures.rs"]
mod text_parallel_e2e_failures;
#[path = "text_parallel_e2e_jsonl.rs"]
mod text_parallel_e2e_jsonl;
#[path = "text_parallel_e2e_late_widening.rs"]
mod text_parallel_e2e_late_widening;
#[path = "text_parallel_e2e_markers.rs"]
mod text_parallel_e2e_markers;
#[path = "text_parallel_e2e_sparse_wide.rs"]
mod text_parallel_e2e_sparse_wide;
#[path = "tsv_output.rs"]
mod tsv_output;
#[path = "txt_sniff_line_endings.rs"]
mod txt_sniff_line_endings;
#[path = "wide_csv_batch_cost.rs"]
mod wide_csv_batch_cost;
#[path = "xml_attribute_walk.rs"]
mod xml_attribute_walk;
#[path = "xml_records/mod.rs"]
mod xml_records;
