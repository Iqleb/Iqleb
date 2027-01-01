#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

mod argv;
mod map;
mod menu;
mod notify;
mod options;
mod path_list;
mod prose;
mod report;
mod webview_runtime;

pub(crate) use argv::{parse_inputs, parse_to};
pub(crate) use map::map_parallel;
pub(crate) use menu::{heal_menu, register_menu, unregister_menu, MenuForms};
#[cfg(test)]
pub(crate) use notify::tests::RecordingNotifier;
pub(crate) use notify::{deliver, Notifier};
pub(crate) use options::shell_convert_options;
pub(crate) use path_list::{with_entry, without_entry};
pub(crate) use prose::is_prose_document;
pub(crate) use report::{
    console_report, file_name_or_path, summarize, BatchSummary, Converted, FileOutcome,
};
pub(crate) use webview_runtime::{refuse_failed_start, refuse_without_webview};
