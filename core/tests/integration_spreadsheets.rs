#[path = "avro_allocation_limits.rs"]
mod avro_allocation_limits;
#[path = "avro_binary_values.rs"]
mod avro_binary_values;
#[path = "avro_block_header_cut.rs"]
mod avro_block_header_cut;
#[path = "avro_blocks.rs"]
mod avro_blocks;
#[path = "avro_bounds_memory.rs"]
mod avro_bounds_memory;
#[path = "avro_damaged_files.rs"]
mod avro_damaged_files;
#[path = "avro_declared_counts.rs"]
mod avro_declared_counts;
#[path = "avro_declared_counts_shapes.rs"]
mod avro_declared_counts_shapes;
#[path = "avro_declared_counts_unaffected.rs"]
mod avro_declared_counts_unaffected;
#[path = "avro_dollar_names.rs"]
mod avro_dollar_names;
#[path = "avro_empty_block_bounds.rs"]
mod avro_empty_block_bounds;
#[path = "avro_nested_item_charge.rs"]
mod avro_nested_item_charge;
#[path = "avro_nested_unions.rs"]
mod avro_nested_unions;
#[path = "avro_predecode_scan.rs"]
mod avro_predecode_scan;
#[path = "avro_scalar_values.rs"]
mod avro_scalar_values;
#[path = "avro_schema_damage_wording.rs"]
mod avro_schema_damage_wording;
#[path = "avro_schema_refusals.rs"]
mod avro_schema_refusals;
#[path = "avro_schema_reuse.rs"]
mod avro_schema_reuse;
#[path = "avro_support.rs"]
mod avro_support;
#[path = "avro_temporals.rs"]
mod avro_temporals;
#[path = "avro_time_fraction.rs"]
mod avro_time_fraction;
#[path = "avro_zero_size_fixed.rs"]
mod avro_zero_size_fixed;
#[path = "calamine_cfb_advisory.rs"]
mod calamine_cfb_advisory;
#[path = "common/mod.rs"]
mod common;
#[path = "damaged_header_wording.rs"]
mod damaged_header_wording;
#[path = "excel_cell_text.rs"]
mod excel_cell_text;
#[path = "excel_damaged_parts/mod.rs"]
mod excel_damaged_parts;
#[path = "excel_dates.rs"]
mod excel_dates;
#[path = "excel_dimensions.rs"]
mod excel_dimensions;
#[path = "excel_encrypted.rs"]
mod excel_encrypted;
#[path = "excel_extent_wording.rs"]
mod excel_extent_wording;
#[path = "excel_legacy_allocation.rs"]
mod excel_legacy_allocation;
#[path = "excel_legacy_container.rs"]
mod excel_legacy_container;
#[path = "excel_limits.rs"]
mod excel_limits;
#[path = "excel_notes.rs"]
mod excel_notes;
#[path = "excel_package_parts.rs"]
mod excel_package_parts;
#[path = "excel_panics.rs"]
mod excel_panics;
#[path = "excel_rows.rs"]
mod excel_rows;
#[path = "excel_shared_strings_temp.rs"]
mod excel_shared_strings_temp;
#[path = "excel_sheets.rs"]
mod excel_sheets;
#[path = "excel_streaming_memory.rs"]
mod excel_streaming_memory;
#[path = "excel_support.rs"]
mod excel_support;
#[path = "excel_surrogate_escapes.rs"]
mod excel_surrogate_escapes;
#[path = "excel_text_items.rs"]
mod excel_text_items;
#[path = "excel_truncated_package.rs"]
mod excel_truncated_package;
#[path = "excel_utf16_parts.rs"]
mod excel_utf16_parts;
#[path = "ods_bom.rs"]
mod ods_bom;
#[path = "ods_boolean_values.rs"]
mod ods_boolean_values;
#[path = "ods_carriage_return.rs"]
mod ods_carriage_return;
#[path = "ods_cdata.rs"]
mod ods_cdata;
#[path = "ods_content_part.rs"]
mod ods_content_part;
#[path = "ods_damage_tags.rs"]
mod ods_damage_tags;
#[path = "ods_element_depth.rs"]
mod ods_element_depth;
#[path = "ods_element_depth_memory.rs"]
mod ods_element_depth_memory;
#[path = "ods_manifest.rs"]
mod ods_manifest;
#[path = "ods_namespace_prefixes.rs"]
mod ods_namespace_prefixes;
#[path = "ods_pre1900_dates.rs"]
mod ods_pre1900_dates;
#[path = "ods_refusal_tags.rs"]
mod ods_refusal_tags;
#[path = "ods_value_refusal_tags.rs"]
mod ods_value_refusal_tags;
#[path = "ods_whitespace.rs"]
mod ods_whitespace;
#[path = "ods_write.rs"]
mod ods_write;
#[path = "ods_write_portability.rs"]
mod ods_write_portability;
#[path = "ods_xlsb.rs"]
mod ods_xlsb;
#[path = "refusal_detail_tags.rs"]
mod refusal_detail_tags;
#[path = "refusal_misnamed_causes.rs"]
mod refusal_misnamed_causes;
#[path = "repeated_text_cells.rs"]
mod repeated_text_cells;
#[path = "sheet_names_byte_order_marks.rs"]
mod sheet_names_byte_order_marks;
#[path = "spreadsheet_superscripts.rs"]
mod spreadsheet_superscripts;
#[path = "temp_folder_text.rs"]
mod temp_folder_text;
#[path = "workbook_content.rs"]
mod workbook_content;
#[path = "workbook_damaged_late_part.rs"]
mod workbook_damaged_late_part;
#[path = "workbook_damaged_wording.rs"]
mod workbook_damaged_wording;
#[path = "workbook_iso_cells.rs"]
mod workbook_iso_cells;
#[path = "workbook_iso_fraction.rs"]
mod workbook_iso_fraction;
#[path = "workbook_iso_seconds.rs"]
mod workbook_iso_seconds;
#[path = "workbook_limit_tags.rs"]
mod workbook_limit_tags;
#[path = "workbook_mimetype_part.rs"]
mod workbook_mimetype_part;
#[path = "xls_alternate_record_ids.rs"]
mod xls_alternate_record_ids;
#[path = "xls_alternate_record_ids_passes.rs"]
mod xls_alternate_record_ids_passes;
#[path = "xls_bare_biff.rs"]
mod xls_bare_biff;
#[path = "xls_biff5_unreadable_code_pages.rs"]
mod xls_biff5_unreadable_code_pages;
#[path = "xls_byte_order_marks.rs"]
mod xls_byte_order_marks;
#[cfg(target_os = "linux")]
#[path = "xls_damaged_dimensions.rs"]
mod xls_damaged_dimensions;
#[path = "xls_early_biff_alternate_formulas.rs"]
mod xls_early_biff_alternate_formulas;
#[path = "xls_early_biff_probe.rs"]
mod xls_early_biff_probe;
#[path = "xls_early_biff_regressions.rs"]
mod xls_early_biff_regressions;
#[path = "xls_formula_overrun.rs"]
mod xls_formula_overrun;
#[path = "xls_formula_string_continue.rs"]
mod xls_formula_string_continue;
#[path = "xls_formula_wide_string.rs"]
mod xls_formula_wide_string;
#[path = "xls_label_byte_order_marks.rs"]
mod xls_label_byte_order_marks;
#[path = "xls_nested_workbook_stream.rs"]
mod xls_nested_workbook_stream;
#[path = "xls_reader_seeded.rs"]
mod xls_reader_seeded;
#[path = "xls_repair_temp.rs"]
mod xls_repair_temp;
#[path = "xls_short_globals.rs"]
mod xls_short_globals;
#[path = "xls_short_last_sector.rs"]
mod xls_short_last_sector;
#[path = "xls_short_records.rs"]
mod xls_short_records;
#[path = "xls_short_text_results.rs"]
mod xls_short_text_results;
#[path = "xls_sst_continuation_bound.rs"]
mod xls_sst_continuation_bound;
#[path = "xls_sst_surrogate.rs"]
mod xls_sst_surrogate;
#[path = "xls_stale_mini_fat_header.rs"]
mod xls_stale_mini_fat_header;
#[path = "xls_stream_names.rs"]
mod xls_stream_names;
#[path = "xls_stream_sector_sharing.rs"]
mod xls_stream_sector_sharing;
#[path = "xls_truncated.rs"]
mod xls_truncated;
#[path = "xls_unwalkable_container.rs"]
mod xls_unwalkable_container;
#[path = "xls_xlsb_damaged_wording.rs"]
mod xls_xlsb_damaged_wording;
#[path = "xlsb_epoch_serial_zero.rs"]
mod xlsb_epoch_serial_zero;
#[path = "xlsb_layout_seeded.rs"]
mod xlsb_layout_seeded;
#[path = "xlsb_package_checksums.rs"]
mod xlsb_package_checksums;
#[path = "xlsb_reader_seeded.rs"]
mod xlsb_reader_seeded;
#[path = "xlsb_record_size_guards.rs"]
mod xlsb_record_size_guards;
#[path = "xlsb_repeated_cells.rs"]
mod xlsb_repeated_cells;
#[path = "xlsb_rk_parity.rs"]
mod xlsb_rk_parity;
#[path = "xlsb_short_records.rs"]
mod xlsb_short_records;
#[path = "xlsb_text_charge.rs"]
mod xlsb_text_charge;
#[path = "xlsx_column_advice.rs"]
mod xlsx_column_advice;
#[path = "xlsx_column_widths.rs"]
mod xlsx_column_widths;
#[path = "xlsx_damage_tags.rs"]
mod xlsx_damage_tags;
#[path = "xlsx_decimal.rs"]
mod xlsx_decimal;
#[path = "xlsx_decimal_precision.rs"]
mod xlsx_decimal_precision;
#[path = "xlsx_deterministic.rs"]
mod xlsx_deterministic;
#[path = "xlsx_duplicate_header.rs"]
mod xlsx_duplicate_header;
#[path = "xlsx_element_depth.rs"]
mod xlsx_element_depth;
#[path = "xlsx_element_depth_memory.rs"]
mod xlsx_element_depth_memory;
#[path = "xlsx_empty_header.rs"]
mod xlsx_empty_header;
#[path = "xlsx_empty_shared_string.rs"]
mod xlsx_empty_shared_string;
#[path = "xlsx_error_only_sheet.rs"]
mod xlsx_error_only_sheet;
#[path = "xlsx_error_text.rs"]
mod xlsx_error_text;
#[path = "xlsx_header_disagreement.rs"]
mod xlsx_header_disagreement;
#[path = "xlsx_header_errors.rs"]
mod xlsx_header_errors;
#[path = "xlsx_integer_precision.rs"]
mod xlsx_integer_precision;
#[path = "xlsx_missing_workbook.rs"]
mod xlsx_missing_workbook;
#[path = "xlsx_non_finite.rs"]
mod xlsx_non_finite;
#[path = "xlsx_note_columns.rs"]
mod xlsx_note_columns;
#[path = "xlsx_open_memory.rs"]
mod xlsx_open_memory;
#[path = "xlsx_part_inflation_ratio.rs"]
mod xlsx_part_inflation_ratio;
#[path = "xlsx_producer_properties.rs"]
mod xlsx_producer_properties;
#[path = "xlsx_reader_memory.rs"]
mod xlsx_reader_memory;
#[path = "xlsx_resolved_text_ceiling.rs"]
mod xlsx_resolved_text_ceiling;
#[path = "xlsx_sheet_name_escapes.rs"]
mod xlsx_sheet_name_escapes;
#[path = "xlsx_split.rs"]
mod xlsx_split;
#[path = "xlsx_split_by.rs"]
mod xlsx_split_by;
#[path = "xlsx_split_plan.rs"]
mod xlsx_split_plan;
#[path = "xlsx_split_verify.rs"]
mod xlsx_split_verify;
#[path = "xlsx_timestamp_collision.rs"]
mod xlsx_timestamp_collision;
#[path = "xlsx_timestamp_precision/mod.rs"]
mod xlsx_timestamp_precision;
#[path = "xlsx_unreadable_sheet_entry.rs"]
mod xlsx_unreadable_sheet_entry;
#[path = "zip_host_byte.rs"]
mod zip_host_byte;
