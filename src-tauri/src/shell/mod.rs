mod console;
mod convert;
mod failed_start;
mod menu;
mod notify;
mod open_in_excel;
mod open_with;
mod registry;
mod shell_open;
mod unknown_types;
mod user_path;

pub use console::attach_parent_console;
pub use convert::convert_silent;
pub(crate) use failed_start::{alert_when_the_start_fails, mark_started};
pub(crate) use menu::SystemMenu;
pub(crate) use notify::SystemNotifier;
pub(crate) use open_in_excel::{open_in_excel, take_result_to_show};
pub(crate) use user_path::{add_to_user_path, remove_from_user_path};
