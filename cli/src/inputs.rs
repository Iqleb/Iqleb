mod compression;
mod created_dirs;
mod expand;
mod mirror;
mod option_fit;
mod options;
mod output_name;
mod protected;
mod source;
mod token_alias;
mod walk;

#[cfg(test)]
mod folder_suggestion_tests;
#[cfg(test)]
mod tests;

pub(crate) use compression::apply_output_compression;
pub(crate) use created_dirs::{
    check_output_dir_is_folder, contained_output_dir, create_output_dir, remove_created_dirs,
    CreatedDirs,
};
#[cfg(test)]
pub(crate) use expand::expand_inputs;
pub(crate) use expand::expand_inputs_outside;
pub(crate) use mirror::{destination_dir, exclude_generated, mirror_root};
pub(crate) use option_fit::{check_options_fit, check_slide_dpi, check_svg_size};
pub(crate) use options::{
    parse_selector, refuse_options, reject_fail_on_loss_document, reject_inapplicable_output_flags,
    reject_max_size_off_jpeg_image, reject_stream_selection_off_video, reject_svg_size_off_svg,
    typed_selector_flag,
};
pub(crate) use output_name::default_output_for;
pub(crate) use protected::{check_output_is_not_schema_file, protect_schema_file};
pub(crate) use source::{check_regular_input, input_format, missing_input};
pub(crate) use token_alias::{alias_inputs, check_output_is_not_source, shown, source_of};
