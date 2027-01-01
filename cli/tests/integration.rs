#[path = "addon_changes.rs"]
mod addon_changes;
#[path = "addon_conversion.rs"]
mod addon_conversion;
#[path = "addon_interrupt.rs"]
mod addon_interrupt;
#[path = "addon_refusals.rs"]
mod addon_refusals;
#[path = "addon_same_name.rs"]
mod addon_same_name;
#[path = "addon_target_refusals.rs"]
mod addon_target_refusals;
#[path = "addon_unavailable.rs"]
mod addon_unavailable;
#[path = "addons_check.rs"]
mod addons_check;
#[path = "addons_command.rs"]
mod addons_command;
#[path = "address_space_arenas.rs"]
mod address_space_arenas;
#[path = "address_space_budget.rs"]
mod address_space_budget;
#[path = "address_space_jobs.rs"]
mod address_space_jobs;
#[path = "all_sheets.rs"]
mod all_sheets;
#[path = "animation_ceiling_plan.rs"]
mod animation_ceiling_plan;
#[path = "apng_lossless.rs"]
mod apng_lossless;
#[path = "apng_lossless_pdf.rs"]
mod apng_lossless_pdf;
#[path = "archive_routes.rs"]
mod archive_routes;
#[path = "archive_sevenz.rs"]
mod archive_sevenz;
#[path = "arrow_experimental_compression.rs"]
mod arrow_experimental_compression;
#[path = "arrow_legacy_without_batches.rs"]
mod arrow_legacy_without_batches;
#[path = "arrow_narrow_decimals.rs"]
mod arrow_narrow_decimals;
#[path = "arrow_union_dry_run.rs"]
mod arrow_union_dry_run;
#[path = "audio_damaged_frames.rs"]
mod audio_damaged_frames;
#[path = "audio_help_wording.rs"]
mod audio_help_wording;
#[path = "audio_options.rs"]
mod audio_options;
#[path = "audio_routes.rs"]
mod audio_routes;
#[path = "audio_self_conversion.rs"]
mod audio_self_conversion;
#[path = "avro_schema_width.rs"]
mod avro_schema_width;
#[path = "batch_collisions.rs"]
mod batch_collisions;
#[path = "batch_conflicts.rs"]
mod batch_conflicts;
#[path = "batch_failure_kinds.rs"]
mod batch_failure_kinds;
#[path = "batch_failure_names.rs"]
mod batch_failure_names;
#[path = "batch_input_refusals.rs"]
mod batch_input_refusals;
#[path = "batch_inputs.rs"]
mod batch_inputs;
#[path = "batch_json_summary.rs"]
mod batch_json_summary;
#[path = "batch_log_order.rs"]
mod batch_log_order;
#[path = "batch_output_dir.rs"]
mod batch_output_dir;
#[path = "batch_parallel.rs"]
mod batch_parallel;
#[path = "batch_skip_existing.rs"]
mod batch_skip_existing;
#[path = "batch_support.rs"]
mod batch_support;
#[path = "batch_verify.rs"]
mod batch_verify;
#[path = "bidi_output_names.rs"]
mod bidi_output_names;
#[path = "bidi_printed_names.rs"]
mod bidi_printed_names;
#[path = "blank_header_collision.rs"]
mod blank_header_collision;
#[path = "blank_sheets_and_missing_inputs.rs"]
mod blank_sheets_and_missing_inputs;
#[path = "caption_ass_routes.rs"]
mod caption_ass_routes;
#[path = "caption_encodings.rs"]
mod caption_encodings;
#[path = "caption_output_blame.rs"]
mod caption_output_blame;
#[path = "caption_plain_text.rs"]
mod caption_plain_text;
#[path = "caption_refusal_wording.rs"]
mod caption_refusal_wording;
#[path = "caption_routes.rs"]
mod caption_routes;
#[path = "caption_ttml_routes.rs"]
mod caption_ttml_routes;
#[path = "chart_sheets.rs"]
mod chart_sheets;
#[path = "cli_reference_quotes.rs"]
mod cli_reference_quotes;
#[path = "codec_routes.rs"]
mod codec_routes;
#[path = "collision_advice.rs"]
mod collision_advice;
#[path = "column_types.rs"]
mod column_types;
#[path = "combine_refusals.rs"]
mod combine_refusals;
#[path = "comic_page_memory.rs"]
mod comic_page_memory;
#[path = "common/mod.rs"]
mod common;
#[path = "compressed_input_wrappers.rs"]
mod compressed_input_wrappers;
#[path = "compressed_output_names.rs"]
mod compressed_output_names;
#[path = "compressed_truncation.rs"]
mod compressed_truncation;
#[path = "created_dirs.rs"]
mod created_dirs;
#[path = "csv_detected_delimiter.rs"]
mod csv_detected_delimiter;
#[path = "csv_detected_encoding.rs"]
mod csv_detected_encoding;
#[path = "csv_parallel_headers.rs"]
mod csv_parallel_headers;
#[path = "decimal_precision_note_wording.rs"]
mod decimal_precision_note_wording;
#[path = "deck_images.rs"]
mod deck_images;
#[path = "decoder_memory_limit.rs"]
mod decoder_memory_limit;
#[path = "delimited_decimal_precision.rs"]
mod delimited_decimal_precision;
#[path = "delimited_options_refusal.rs"]
mod delimited_options_refusal;
#[path = "delimited_output.rs"]
mod delimited_output;
#[path = "delimited_utc_marker_note.rs"]
mod delimited_utc_marker_note;
#[path = "desktop_command_lines.rs"]
mod desktop_command_lines;
#[path = "dialog_sheets.rs"]
mod dialog_sheets;
#[path = "document_staging_temp.rs"]
mod document_staging_temp;
#[path = "document_to_html.rs"]
mod document_to_html;
#[path = "docx.rs"]
mod docx;
#[path = "docx_write_errors.rs"]
mod docx_write_errors;
#[path = "dry_run.rs"]
mod dry_run;
#[path = "dry_run_agreement.rs"]
mod dry_run_agreement;
#[path = "dry_run_column_types.rs"]
mod dry_run_column_types;
#[path = "dry_run_destinations.rs"]
mod dry_run_destinations;
#[path = "dry_run_dialect_collisions.rs"]
mod dry_run_dialect_collisions;
#[path = "dry_run_differential.rs"]
mod dry_run_differential;
#[path = "dry_run_fanout.rs"]
mod dry_run_fanout;
#[path = "dry_run_image_options.rs"]
mod dry_run_image_options;
#[path = "dry_run_option_refusals.rs"]
mod dry_run_option_refusals;
#[path = "dry_run_output_delimiter.rs"]
mod dry_run_output_delimiter;
#[path = "dry_run_part_units.rs"]
mod dry_run_part_units;
#[path = "dry_run_same_format.rs"]
mod dry_run_same_format;
#[path = "dry_run_sheet_names.rs"]
mod dry_run_sheet_names;
#[path = "dry_run_wording.rs"]
mod dry_run_wording;
#[path = "early_failure_json.rs"]
mod early_failure_json;
#[path = "empty_inputs.rs"]
mod empty_inputs;
#[path = "empty_txt_document.rs"]
mod empty_txt_document;
#[path = "epub_input.rs"]
mod epub_input;
#[path = "exit_codes.rs"]
mod exit_codes;
#[path = "fail_on_loss.rs"]
mod fail_on_loss;
#[path = "fail_on_loss_documents.rs"]
mod fail_on_loss_documents;
#[path = "fail_on_loss_exit_code.rs"]
mod fail_on_loss_exit_code;
#[path = "fanout_byte_ceiling.rs"]
mod fanout_byte_ceiling;
#[path = "fanout_ceiling.rs"]
mod fanout_ceiling;
#[path = "fanout_fail_on_loss.rs"]
mod fanout_fail_on_loss;
#[path = "fanout_failure_lines.rs"]
mod fanout_failure_lines;
#[path = "fanout_stream_options.rs"]
mod fanout_stream_options;
#[path = "fb2_markdown_stdout.rs"]
mod fb2_markdown_stdout;
#[path = "fb2_zip_input.rs"]
mod fb2_zip_input;
#[path = "fixed_width_delimited_text.rs"]
mod fixed_width_delimited_text;
#[path = "flat_glob_output_dir.rs"]
mod flat_glob_output_dir;
#[path = "folder_unchanged.rs"]
mod folder_unchanged;
#[path = "font_routes.rs"]
mod font_routes;
#[path = "formats.rs"]
mod formats;
#[path = "formats_maturity.rs"]
mod formats_maturity;
#[path = "formats_plain_text.rs"]
mod formats_plain_text;
#[path = "gif_encode_memory.rs"]
mod gif_encode_memory;
#[path = "glob_bracket_folders.rs"]
mod glob_bracket_folders;
#[cfg(unix)]
#[path = "glob_symlink_cycles.rs"]
mod glob_symlink_cycles;
#[cfg(windows)]
#[path = "glob_verbatim_paths.rs"]
mod glob_verbatim_paths;
#[path = "gpx_staging_temp.rs"]
mod gpx_staging_temp;
#[path = "gzip_routes.rs"]
mod gzip_routes;
#[path = "html_tables.rs"]
mod html_tables;
#[path = "html_to_documents.rs"]
mod html_to_documents;
#[path = "hyphen_input_names.rs"]
mod hyphen_input_names;
#[path = "image_decoder_budget_bounds.rs"]
mod image_decoder_budget_bounds;
#[path = "image_decoder_layout_advice.rs"]
mod image_decoder_layout_advice;
#[path = "image_decoder_limit_budget.rs"]
mod image_decoder_limit_budget;
#[path = "image_icons.rs"]
mod image_icons;
#[path = "image_jobs_advice.rs"]
mod image_jobs_advice;
#[path = "image_other_decoder_limits.rs"]
mod image_other_decoder_limits;
#[path = "image_raw_preview.rs"]
mod image_raw_preview;
#[path = "image_sample_depth.rs"]
mod image_sample_depth;
#[path = "image_small_rasters.rs"]
mod image_small_rasters;
#[path = "image_svg.rs"]
mod image_svg;
#[path = "image_to_pdf/mod.rs"]
mod image_to_pdf;
#[path = "images_apng.rs"]
mod images_apng;
#[path = "images_convert.rs"]
mod images_convert;
#[path = "images_notes.rs"]
mod images_notes;
#[path = "images_pages.rs"]
mod images_pages;
#[path = "images_quality.rs"]
mod images_quality;
#[path = "images_stdin_verify.rs"]
mod images_stdin_verify;
#[path = "images_support.rs"]
mod images_support;
#[path = "images_tiff.rs"]
mod images_tiff;
#[path = "images_tiff_refusal.rs"]
mod images_tiff_refusal;
#[path = "inapplicable_output_flags.rs"]
mod inapplicable_output_flags;
#[path = "input_dialect.rs"]
mod input_dialect;
#[path = "input_encoding.rs"]
mod input_encoding;
#[path = "input_encoding_help.rs"]
mod input_encoding_help;
#[path = "inspect_display_width.rs"]
mod inspect_display_width;
#[path = "inspect_json.rs"]
mod inspect_json;
#[path = "inspect_prose_txt_options.rs"]
mod inspect_prose_txt_options;
#[path = "inspect_sheet_all.rs"]
mod inspect_sheet_all;
#[path = "inspect_single_column_txt.rs"]
mod inspect_single_column_txt;
#[path = "inspect_unambiguous.rs"]
mod inspect_unambiguous;
#[path = "inspect_video_streams.rs"]
mod inspect_video_streams;
#[path = "interrupt.rs"]
mod interrupt;
#[path = "json_contracts.rs"]
mod json_contracts;
#[path = "json_delimiter_warnings.rs"]
mod json_delimiter_warnings;
#[path = "json_field_limit_output.rs"]
mod json_field_limit_output;
#[path = "json_field_sets.rs"]
mod json_field_sets;
#[path = "json_record_limit_output.rs"]
mod json_record_limit_output;
#[path = "keep_structure.rs"]
mod keep_structure;
#[path = "list_sheets.rs"]
mod list_sheets;
#[path = "markdown_to_docx.rs"]
mod markdown_to_docx;
#[path = "markdown_to_plain_text.rs"]
mod markdown_to_plain_text;
#[path = "max_size_bounds.rs"]
mod max_size_bounds;
#[path = "max_size_refusals.rs"]
mod max_size_refusals;
#[path = "max_size_wording.rs"]
mod max_size_wording;
#[path = "mbox_messages.rs"]
mod mbox_messages;
#[path = "mismatched_content_hints.rs"]
mod mismatched_content_hints;
#[path = "model_inspect.rs"]
mod model_inspect;
#[path = "negative_option_values.rs"]
mod negative_option_values;
#[path = "nested_non_finite_stdout.rs"]
mod nested_non_finite_stdout;
#[cfg(windows)]
#[path = "network_path_output.rs"]
mod network_path_output;
#[path = "non_cell_sheets.rs"]
mod non_cell_sheets;
#[cfg(unix)]
#[path = "non_regular_inputs.rs"]
mod non_regular_inputs;
#[path = "non_tabular_rows.rs"]
mod non_tabular_rows;
#[path = "non_utf8_input.rs"]
mod non_utf8_input;
#[path = "non_utf8_names.rs"]
mod non_utf8_names;
#[path = "notebook_input.rs"]
mod notebook_input;
#[path = "numeric_option_refusals.rs"]
mod numeric_option_refusals;
#[path = "ods_content_part.rs"]
mod ods_content_part;
#[path = "ods_control_character_target.rs"]
mod ods_control_character_target;
#[path = "ods_namespace_prefixes.rs"]
mod ods_namespace_prefixes;
#[path = "ods_temporary_copy.rs"]
mod ods_temporary_copy;
#[path = "odt_summary_line.rs"]
mod odt_summary_line;
#[cfg(target_os = "linux")]
#[path = "offline_socket_guard.rs"]
mod offline_socket_guard;
#[cfg(not(target_os = "linux"))]
#[path = "offline_socket_guard_elsewhere.rs"]
mod offline_socket_guard_elsewhere;
#[path = "open_file_limit.rs"]
mod open_file_limit;
#[path = "option_refusal_summaries.rs"]
mod option_refusal_summaries;
#[path = "option_validation.rs"]
mod option_validation;
#[path = "option_value_exit_codes.rs"]
mod option_value_exit_codes;
#[path = "output_aliases.rs"]
mod output_aliases;
#[path = "output_compression.rs"]
mod output_compression;
#[path = "output_exists.rs"]
mod output_exists;
#[path = "output_extension_inference.rs"]
mod output_extension_inference;
#[path = "page_all_apng_fan_out.rs"]
mod page_all_apng_fan_out;
#[path = "page_all_decoder_budget.rs"]
mod page_all_decoder_budget;
#[path = "page_all_pnm_names.rs"]
mod page_all_pnm_names;
#[path = "parquet_empty_structs.rs"]
mod parquet_empty_structs;
#[path = "parquet_size_report.rs"]
mod parquet_size_report;
#[path = "path_escaping.rs"]
mod path_escaping;
#[path = "path_names.rs"]
mod path_names;
#[path = "pdf_to_docx.rs"]
mod pdf_to_docx;
#[path = "piping_closed_stdout.rs"]
mod piping_closed_stdout;
#[path = "piping_contracts.rs"]
mod piping_contracts;
#[path = "piping_destinations.rs"]
mod piping_destinations;
#[path = "piping_from_flag.rs"]
mod piping_from_flag;
#[path = "piping_inapplicable_options.rs"]
mod piping_inapplicable_options;
#[path = "piping_refusals.rs"]
mod piping_refusals;
#[path = "piping_selectors.rs"]
mod piping_selectors;
#[path = "piping_sqlite.rs"]
mod piping_sqlite;
#[path = "piping_staging.rs"]
mod piping_staging;
#[path = "piping_stdout.rs"]
mod piping_stdout;
#[path = "piping_support.rs"]
mod piping_support;
#[path = "plain_text_input.rs"]
mod plain_text_input;
#[path = "plain_text_summary_line.rs"]
mod plain_text_summary_line;
#[path = "presentation_inspect/mod.rs"]
mod presentation_inspect;
#[path = "presentation_pdf/mod.rs"]
mod presentation_pdf;
#[cfg(unix)]
#[path = "private_working_copies.rs"]
mod private_working_copies;
#[path = "psv.rs"]
mod psv;
#[path = "readme_matrix.rs"]
mod readme_matrix;
#[path = "recovered_panics.rs"]
mod recovered_panics;
#[path = "refusal_messages.rs"]
mod refusal_messages;
#[cfg(windows)]
#[path = "replace_open_file.rs"]
mod replace_open_file;
#[cfg(target_os = "linux")]
#[path = "replace_refused.rs"]
mod replace_refused;
#[path = "rtf_cli.rs"]
mod rtf_cli;
#[path = "rtfd_and_text_clipping.rs"]
mod rtfd_and_text_clipping;
#[path = "schema_file_output.rs"]
mod schema_file_output;
#[path = "selector_refusals.rs"]
mod selector_refusals;
#[path = "sheet_help_wording.rs"]
mod sheet_help_wording;
#[path = "skip_existing_output_is_input.rs"]
mod skip_existing_output_is_input;
#[cfg(unix)]
#[path = "source_root_link_collisions.rs"]
mod source_root_link_collisions;
#[path = "source_root_requires_output_dir.rs"]
mod source_root_requires_output_dir;
#[path = "split_by.rs"]
mod split_by;
#[path = "split_plan.rs"]
mod split_plan;
#[path = "split_rows.rs"]
mod split_rows;
#[path = "split_verify.rs"]
mod split_verify;
#[path = "sqlite_companions.rs"]
mod sqlite_companions;
#[path = "sqlite_no_tables.rs"]
mod sqlite_no_tables;
#[path = "sqlite_unavailable_table_list.rs"]
mod sqlite_unavailable_table_list;
#[path = "staging_mode.rs"]
mod staging_mode;
#[path = "stdin_document_title.rs"]
mod stdin_document_title;
#[path = "stdin_model_library.rs"]
mod stdin_model_library;
#[path = "stdin_sheet_all.rs"]
mod stdin_sheet_all;
#[path = "stdin_sidecars.rs"]
mod stdin_sidecars;
#[path = "stdin_temp_folder.rs"]
mod stdin_temp_folder;
#[path = "stdout_closed_descriptor.rs"]
mod stdout_closed_descriptor;
#[path = "stdout_lost.rs"]
mod stdout_lost;
#[path = "stdout_read_only.rs"]
mod stdout_read_only;
#[path = "structure.rs"]
mod structure;
#[path = "table_pdf_options.rs"]
mod table_pdf_options;
#[path = "tables.rs"]
mod tables;
#[path = "tar_output_names.rs"]
mod tar_output_names;
#[path = "temp_folder_text.rs"]
mod temp_folder_text;
#[path = "template_workbooks.rs"]
mod template_workbooks;
#[path = "text_detected_encoding.rs"]
mod text_detected_encoding;
#[path = "thread_limit.rs"]
mod thread_limit;
#[path = "tsv_output.rs"]
mod tsv_output;
#[path = "tuning_env_values.rs"]
mod tuning_env_values;
#[path = "txt_target_reader.rs"]
mod txt_target_reader;
#[path = "type_notes.rs"]
mod type_notes;
#[path = "umask_any.rs"]
mod umask_any;
#[path = "unannounced_compression.rs"]
mod unannounced_compression;
#[path = "unreadable_txt_read_error.rs"]
mod unreadable_txt_read_error;
#[path = "verify_help_wording.rs"]
mod verify_help_wording;
#[path = "verify_markdown_structure.rs"]
mod verify_markdown_structure;
#[path = "verify_routes_report_a_failed_check.rs"]
mod verify_routes_report_a_failed_check;
#[path = "verify_values.rs"]
mod verify_values;
#[path = "verify_values_target_refusal.rs"]
mod verify_values_target_refusal;
#[path = "verify_xls_targets.rs"]
mod verify_xls_targets;
#[path = "video_audio_plan.rs"]
mod video_audio_plan;
#[path = "video_audio_routes.rs"]
mod video_audio_routes;
#[path = "video_mpeg_routes.rs"]
mod video_mpeg_routes;
#[path = "video_streams.rs"]
mod video_streams;
#[path = "webp_output_budget.rs"]
mod webp_output_budget;
#[path = "write_failure_wording.rs"]
mod write_failure_wording;
#[path = "xlsb_temp.rs"]
mod xlsb_temp;
#[path = "xlsx_write_errors.rs"]
mod xlsx_write_errors;
#[path = "xml_records.rs"]
mod xml_records;
#[path = "xpt_memory.rs"]
mod xpt_memory;
