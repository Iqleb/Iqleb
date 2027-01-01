#[path = "audio_alac/mod.rs"]
mod audio_alac;
#[path = "audio_caf_au/mod.rs"]
mod audio_caf_au;
#[path = "audio_formats/mod.rs"]
mod audio_formats;
#[path = "audio_hostile/mod.rs"]
mod audio_hostile;
#[path = "audio_m4a/mod.rs"]
mod audio_m4a;
#[path = "audio_pipeline/mod.rs"]
mod audio_pipeline;
#[path = "caption_line_split_memory.rs"]
mod caption_line_split_memory;
#[path = "captions/mod.rs"]
mod captions;
#[path = "comic_pdf/mod.rs"]
mod comic_pdf;
#[path = "common/mod.rs"]
mod common;
#[path = "deck_image/mod.rs"]
mod deck_image;
#[path = "docx_write_spacing.rs"]
mod docx_write_spacing;
#[path = "edge_cases_formats.rs"]
mod edge_cases_formats;
#[path = "edge_cases_lrc.rs"]
mod edge_cases_lrc;
#[path = "edge_cases_obj.rs"]
mod edge_cases_obj;
#[path = "edge_cases_ply.rs"]
mod edge_cases_ply;
#[path = "edge_cases_samples.rs"]
mod edge_cases_samples;
#[path = "edge_cases_sfnt.rs"]
mod edge_cases_sfnt;
#[path = "edge_cases_srt.rs"]
mod edge_cases_srt;
#[path = "edge_cases_stl.rs"]
mod edge_cases_stl;
#[path = "edge_cases_sub_station.rs"]
mod edge_cases_sub_station;
#[path = "edge_cases_text_formats.rs"]
mod edge_cases_text_formats;
#[path = "edge_cases_vtt.rs"]
mod edge_cases_vtt;
#[path = "edge_cases_web_fonts.rs"]
mod edge_cases_web_fonts;
#[path = "fanout_byte_ceiling.rs"]
mod fanout_byte_ceiling;
#[path = "font_formats/mod.rs"]
mod font_formats;
#[path = "font_hostile/mod.rs"]
mod font_hostile;
#[path = "image_axis_cap.rs"]
mod image_axis_cap;
#[path = "image_damaged_wording.rs"]
mod image_damaged_wording;
#[path = "image_declared_axis.rs"]
mod image_declared_axis;
#[path = "image_decoder_limit.rs"]
mod image_decoder_limit;
#[path = "image_decoder_panic.rs"]
mod image_decoder_panic;
#[path = "image_duplicate_tiff_tag.rs"]
mod image_duplicate_tiff_tag;
#[path = "image_empty_axis.rs"]
mod image_empty_axis;
#[path = "image_helper_refusal_tags.rs"]
mod image_helper_refusal_tags;
#[path = "image_icon_fit.rs"]
mod image_icon_fit;
#[path = "image_pdf/mod.rs"]
mod image_pdf;
#[path = "image_pdf_density_orientation.rs"]
mod image_pdf_density_orientation;
#[path = "image_png_adler32.rs"]
mod image_png_adler32;
#[path = "image_refusal_tags.rs"]
mod image_refusal_tags;
#[path = "image_thumbnail.rs"]
mod image_thumbnail;
#[path = "image_thumbnail_formats.rs"]
mod image_thumbnail_formats;
#[path = "image_variant_refusal.rs"]
mod image_variant_refusal;
#[path = "image_wrong_extension.rs"]
mod image_wrong_extension;
#[path = "images/mod.rs"]
mod images;
#[path = "media_funnel_refusal_tags.rs"]
mod media_funnel_refusal_tags;
#[path = "model_formats/mod.rs"]
mod model_formats;
#[path = "pdf_drawings.rs"]
mod pdf_drawings;
#[path = "pdf_exporter_outcomes.rs"]
mod pdf_exporter_outcomes;
#[path = "pdf_import_actions_and_attachments.rs"]
mod pdf_import_actions_and_attachments;
#[path = "pdf_import_document_info.rs"]
mod pdf_import_document_info;
#[path = "pdf_import_page_geometry.rs"]
mod pdf_import_page_geometry;
#[path = "pdf_import_revisions.rs"]
mod pdf_import_revisions;
#[path = "pdf_import_support.rs"]
mod pdf_import_support;
#[path = "pdf_import_syntax.rs"]
mod pdf_import_syntax;
#[path = "pdf_import_tables.rs"]
mod pdf_import_tables;
#[path = "pdf_import_text_positions.rs"]
mod pdf_import_text_positions;
#[path = "pdf_links/mod.rs"]
mod pdf_links;
#[path = "pdf_outline/mod.rs"]
mod pdf_outline;
#[path = "pdf_page_box.rs"]
mod pdf_page_box;
#[path = "pdf_shaped_clusters.rs"]
mod pdf_shaped_clusters;
#[path = "pdf_tables_xlsx/mod.rs"]
mod pdf_tables_xlsx;
#[path = "pdf_text_rendering.rs"]
mod pdf_text_rendering;
#[path = "pdf_to_docx_actualtext.rs"]
mod pdf_to_docx_actualtext;
#[path = "pdf_to_docx_artifact_keys.rs"]
mod pdf_to_docx_artifact_keys;
#[path = "pdf_to_docx_contents.rs"]
mod pdf_to_docx_contents;
#[path = "pdf_to_docx_empty_flate.rs"]
mod pdf_to_docx_empty_flate;
#[path = "pdf_to_docx_filters.rs"]
mod pdf_to_docx_filters;
#[path = "pdf_to_docx_hex_strings.rs"]
mod pdf_to_docx_hex_strings;
#[path = "pdf_to_docx_images.rs"]
mod pdf_to_docx_images;
#[path = "pdf_to_docx_layout.rs"]
mod pdf_to_docx_layout;
#[path = "pdf_to_docx_marked_content.rs"]
mod pdf_to_docx_marked_content;
#[path = "pdf_to_docx_route.rs"]
mod pdf_to_docx_route;
#[path = "pdf_to_docx_scans.rs"]
mod pdf_to_docx_scans;
#[path = "pdf_to_docx_support.rs"]
mod pdf_to_docx_support;
#[path = "pdf_to_docx_tagged_fixture.rs"]
mod pdf_to_docx_tagged_fixture;
#[path = "pdf_to_docx_text.rs"]
mod pdf_to_docx_text;
#[path = "pdf_to_docx_to_unicode.rs"]
mod pdf_to_docx_to_unicode;
#[path = "pdf_to_docx_trailing_space.rs"]
mod pdf_to_docx_trailing_space;
#[path = "pdf_to_epub/mod.rs"]
mod pdf_to_epub;
#[path = "pdf_to_html/mod.rs"]
mod pdf_to_html;
#[path = "pdf_to_markdown/mod.rs"]
mod pdf_to_markdown;
#[path = "pdf_to_plain_text.rs"]
mod pdf_to_plain_text;
#[path = "pdf_to_pptx/mod.rs"]
mod pdf_to_pptx;
#[path = "pdf_weak_direction.rs"]
mod pdf_weak_direction;
#[path = "slide_render/mod.rs"]
mod slide_render;
#[path = "table_pdf/mod.rs"]
mod table_pdf;
#[path = "tiff_inspect_note.rs"]
mod tiff_inspect_note;
#[path = "video_audio/mod.rs"]
mod video_audio;
#[path = "video_formats/mod.rs"]
mod video_formats;
#[path = "video_hostile/mod.rs"]
mod video_hostile;
#[path = "video_mpeg/mod.rs"]
mod video_mpeg;
#[path = "video_pipeline/mod.rs"]
mod video_pipeline;
