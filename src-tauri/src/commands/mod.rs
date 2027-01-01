mod announce;
pub(crate) mod app_info;
pub(crate) mod batch;
mod choose_folder;
pub(crate) mod convert;
mod convert_combined;
mod convert_frames;
mod convert_members;
pub(crate) mod convert_plan;
mod convert_sheets;
mod convert_slides;
pub(crate) mod estimate_pdf_pages;
pub(crate) mod extras;
pub(crate) mod inspect;
mod launch_paths;
pub(crate) mod launch_result;
mod notices;
mod open;
pub(crate) mod options;
mod permits;
pub(crate) mod plan_folder;
pub(crate) mod plan_output;
mod plan_pdf_pages;
mod plan_split;
mod update_page;
pub(crate) mod video_plan;

pub(crate) use announce::announce;
pub(crate) use app_info::app_info;
pub(crate) use choose_folder::choose_output_folder;
pub(crate) use convert::{cancel_conversion, convert_file, ActiveConversions};
pub(crate) use convert_combined::convert_combined_pdf;
pub(crate) use convert_frames::convert_frames;
pub(crate) use convert_members::convert_members;
pub(crate) use convert_plan::convert_plan;
pub(crate) use convert_sheets::convert_sheets;
pub(crate) use convert_slides::convert_slides;
pub(crate) use estimate_pdf_pages::estimate_pdf_pages;
pub(crate) use inspect::{file_sizes, icon_fits, image_thumbnail, inspect_file};
#[cfg(target_os = "macos")]
pub(crate) use launch_paths::opened_paths;
pub(crate) use launch_paths::{take_launch_paths, LaunchPaths};
pub(crate) use launch_result::{take_launch_result, LaunchResult, LaunchedResult};
pub(crate) use notices::third_party_notices;
pub(crate) use open::{
    choose_app_for_path, open_output_path, open_source_path, reveal_output_path, reveal_source_path,
};
pub(crate) use plan_folder::{path_kinds, plan_folder};
pub(crate) use plan_output::plan_output;
pub(crate) use plan_pdf_pages::plan_pdf_pages;
pub(crate) use plan_split::plan_split;
pub(crate) use update_page::open_update_page;
pub(crate) use video_plan::plan_video;

#[cfg(test)]
pub(crate) static FD_HEAVY_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());
