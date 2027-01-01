#[path = "arrow_ipc/mod.rs"]
mod arrow_ipc;
#[path = "arrow_ipc_cut_ends_early.rs"]
mod arrow_ipc_cut_ends_early;
#[path = "arrow_ipc_damaged_wording.rs"]
mod arrow_ipc_damaged_wording;
#[path = "arrow_ipc_declared_counts.rs"]
mod arrow_ipc_declared_counts;
#[path = "arrow_ipc_extension_notes.rs"]
mod arrow_ipc_extension_notes;
#[path = "arrow_ipc_footer.rs"]
mod arrow_ipc_footer;
#[path = "arrow_ipc_large_batch.rs"]
mod arrow_ipc_large_batch;
#[path = "arrow_ipc_legacy_empty.rs"]
mod arrow_ipc_legacy_empty;
#[path = "arrow_ipc_map_keys.rs"]
mod arrow_ipc_map_keys;
#[path = "arrow_ipc_masked_restore.rs"]
mod arrow_ipc_masked_restore;
#[path = "arrow_ipc_reader_hostile_input.rs"]
mod arrow_ipc_reader_hostile_input;
#[path = "arrow_ipc_required_nested.rs"]
mod arrow_ipc_required_nested;
#[path = "arrow_ipc_run_end_charge.rs"]
mod arrow_ipc_run_end_charge;
#[path = "arrow_ipc_view_text_charge.rs"]
mod arrow_ipc_view_text_charge;
#[path = "columnar_dictionary_expansion.rs"]
mod columnar_dictionary_expansion;
#[path = "columnar_text_not_utf8.rs"]
mod columnar_text_not_utf8;
#[path = "columnar_wrong_extension.rs"]
mod columnar_wrong_extension;
#[path = "common/mod.rs"]
mod common;
#[path = "csv_parquet_round_trip_table.rs"]
mod csv_parquet_round_trip_table;
#[path = "damaged_data_pages.rs"]
mod damaged_data_pages;
#[path = "damaged_parquet_footer.rs"]
mod damaged_parquet_footer;
#[path = "inspect_sample_cell_render.rs"]
mod inspect_sample_cell_render;
#[path = "int96.rs"]
mod int96;
#[path = "orc.rs"]
mod orc;
#[path = "orc_corrupt_footer_variants.rs"]
mod orc_corrupt_footer_variants;
#[path = "orc_damaged_column_names.rs"]
mod orc_damaged_column_names;
#[path = "orc_damaged_wording.rs"]
mod orc_damaged_wording;
#[path = "orc_decimal_layout.rs"]
mod orc_decimal_layout;
#[path = "orc_declared_list_counts.rs"]
mod orc_declared_list_counts;
#[path = "orc_dst_wall_clocks.rs"]
mod orc_dst_wall_clocks;
#[path = "orc_empty_struct.rs"]
mod orc_empty_struct;
#[path = "orc_encrypted_columns.rs"]
mod orc_encrypted_columns;
#[path = "orc_footer_codecs.rs"]
mod orc_footer_codecs;
#[path = "orc_footer_row_count.rs"]
mod orc_footer_row_count;
#[path = "orc_fork_panics.rs"]
mod orc_fork_panics;
#[path = "orc_generated_columns.rs"]
mod orc_generated_columns;
#[path = "orc_hardening_generator.rs"]
mod orc_hardening_generator;
#[path = "orc_hardening_support.rs"]
mod orc_hardening_support;
#[path = "orc_lzo_unsupported.rs"]
mod orc_lzo_unsupported;
#[path = "orc_mixed_second_timestamps.rs"]
mod orc_mixed_second_timestamps;
#[path = "orc_narrow_decimals.rs"]
mod orc_narrow_decimals;
#[path = "orc_null_root_union.rs"]
mod orc_null_root_union;
#[path = "orc_rle_v1_wrapping.rs"]
mod orc_rle_v1_wrapping;
#[path = "orc_rle_v2_widths.rs"]
mod orc_rle_v2_widths;
#[path = "orc_schema_tree_preflight.rs"]
mod orc_schema_tree_preflight;
#[path = "orc_stream_set_edits.rs"]
mod orc_stream_set_edits;
#[path = "orc_stripe_scaling.rs"]
mod orc_stripe_scaling;
#[path = "orc_stripe_stats_mismatch.rs"]
mod orc_stripe_stats_mismatch;
#[path = "orc_structure_flips.rs"]
mod orc_structure_flips;
#[path = "orc_support_files.rs"]
mod orc_support_files;
#[path = "orc_tail_entry_counts.rs"]
mod orc_tail_entry_counts;
#[path = "orc_text_not_utf8.rs"]
mod orc_text_not_utf8;
#[path = "orc_text_not_utf8_struct_path.rs"]
mod orc_text_not_utf8_struct_path;
#[path = "orc_type_tree_shapes.rs"]
mod orc_type_tree_shapes;
#[path = "orc_unspecified_decimals.rs"]
mod orc_unspecified_decimals;
#[path = "orc_wide_footer_memory.rs"]
mod orc_wide_footer_memory;
#[path = "orc_writer_zone.rs"]
mod orc_writer_zone;
#[path = "parquet_arrow_hint_trust.rs"]
mod parquet_arrow_hint_trust;
#[path = "parquet_binary_annotation_notes.rs"]
mod parquet_binary_annotation_notes;
#[path = "parquet_bit_packed_levels.rs"]
mod parquet_bit_packed_levels;
#[path = "parquet_brotli_page_size.rs"]
mod parquet_brotli_page_size;
#[path = "parquet_chunk_budget.rs"]
mod parquet_chunk_budget;
#[path = "parquet_chunk_extent.rs"]
mod parquet_chunk_extent;
#[path = "parquet_chunk_size_rows.rs"]
mod parquet_chunk_size_rows;
#[path = "parquet_cut_ends_early.rs"]
mod parquet_cut_ends_early;
#[path = "parquet_damage_wording.rs"]
mod parquet_damage_wording;
#[path = "parquet_dictionary_hints.rs"]
mod parquet_dictionary_hints;
#[path = "parquet_empty_groups.rs"]
mod parquet_empty_groups;
#[path = "parquet_empty_list_element_type.rs"]
mod parquet_empty_list_element_type;
#[path = "parquet_empty_structs.rs"]
mod parquet_empty_structs;
#[path = "parquet_encrypted.rs"]
mod parquet_encrypted;
#[path = "parquet_fixtures.rs"]
mod parquet_fixtures;
#[path = "parquet_footer_cross_check.rs"]
mod parquet_footer_cross_check;
#[path = "parquet_footer_skip_oracle.rs"]
mod parquet_footer_skip_oracle;
#[path = "parquet_foreign_footer_fields.rs"]
mod parquet_foreign_footer_fields;
#[path = "parquet_incremental_string_batches.rs"]
mod parquet_incremental_string_batches;
#[path = "parquet_narrow_decimals.rs"]
mod parquet_narrow_decimals;
#[path = "parquet_nested.rs"]
mod parquet_nested;
#[path = "parquet_nested_text_charge.rs"]
mod parquet_nested_text_charge;
#[path = "parquet_older_writers.rs"]
mod parquet_older_writers;
#[path = "parquet_page_buffers_charge.rs"]
mod parquet_page_buffers_charge;
#[path = "parquet_page_header_checks.rs"]
mod parquet_page_header_checks;
#[path = "parquet_page_integrity.rs"]
mod parquet_page_integrity;
#[path = "parquet_parallel.rs"]
mod parquet_parallel;
#[path = "parquet_reader_row_charge.rs"]
mod parquet_reader_row_charge;
#[path = "parquet_repeated_list_groups.rs"]
mod parquet_repeated_list_groups;
#[path = "parquet_repetition_flip.rs"]
mod parquet_repetition_flip;
#[path = "parquet_schema_consistency.rs"]
mod parquet_schema_consistency;
#[path = "parquet_schema_depth.rs"]
mod parquet_schema_depth;
#[path = "parquet_schema_name_agreement.rs"]
mod parquet_schema_name_agreement;
#[path = "parquet_text_lookup_memory.rs"]
mod parquet_text_lookup_memory;
#[path = "parquet_text_values.rs"]
mod parquet_text_values;
#[path = "parquet_to_arrow_masked_nulls.rs"]
mod parquet_to_arrow_masked_nulls;
#[path = "parquet_unreadable_columns.rs"]
mod parquet_unreadable_columns;
#[path = "parquet_unsupported_features.rs"]
mod parquet_unsupported_features;
#[path = "parquet_uuid_on_int32.rs"]
mod parquet_uuid_on_int32;
#[path = "parquet_v2_uncompressed_flag.rs"]
mod parquet_v2_uncompressed_flag;
#[path = "parquet_wide_schema.rs"]
mod parquet_wide_schema;
#[path = "parquet_zero_dictionary_offset.rs"]
mod parquet_zero_dictionary_offset;
#[path = "parquet_zero_file_rows.rs"]
mod parquet_zero_file_rows;
#[path = "parquet_zstd_independent_readers.rs"]
mod parquet_zstd_independent_readers;
#[path = "preview_error_types.rs"]
mod preview_error_types;
