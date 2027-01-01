#![cfg_attr(all(windows, target_env = "msvc"), allow(linker_messages))]

mod commands;
mod error;
mod finder_menu;
mod history;
mod inputs;
mod known_folders;
mod known_inputs;
mod known_outputs;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", all(test, target_os = "linux")))]
mod open_files;
mod publish;
mod settings;
mod window;

#[cfg(feature = "ts-export")]
pub mod ipc_contract;

#[cfg(windows)]
mod keyboard;
#[cfg(windows)]
mod packaged_menu;
#[cfg(windows)]
mod shell;
mod shell_common;
mod shell_strings;
#[cfg(test)]
mod test_exec;
#[cfg(test)]
mod test_support;

use commands::{
    announce, app_info, cancel_conversion, choose_app_for_path, choose_output_folder,
    convert_combined_pdf, convert_file, convert_frames, convert_members, convert_plan,
    convert_sheets, convert_slides, estimate_pdf_pages, file_sizes, icon_fits, image_thumbnail,
    inspect_file, open_output_path, open_source_path, open_update_page, path_kinds, plan_folder,
    plan_output, plan_pdf_pages, plan_split, plan_video, reveal_output_path, reveal_source_path,
    take_launch_paths, take_launch_result, third_party_notices, ActiveConversions, LaunchPaths,
    LaunchResult, LaunchedResult,
};
use finder_menu::{finder_menu_status, set_finder_menu};
use history::{clear_history, load_history, remove_history_entries};
use known_folders::KnownFolders;
use known_inputs::KnownInputs;
use known_outputs::KnownOutputs;
use settings::{app_context, load_settings, save_settings};
use window::{
    follow_theme, persist_at_exit, persist_window_state, restore_window, track_window_bounds,
    NormalBounds,
};

#[cfg(windows)]
pub fn handle_shell_cli() -> Option<i32> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|a| a.to_str()) {
        Some("register-context-menu") => {
            shell::attach_parent_console();
            Some(shell_common::register_menu(
                &shell::SystemMenu,
                packaged_menu::is_windows_11(),
            ))
        }
        Some("unregister-context-menu") => {
            shell::attach_parent_console();
            Some(shell_common::unregister_menu(&shell::SystemMenu))
        }
        Some("add-to-path") => {
            shell::attach_parent_console();
            Some(shell::add_to_user_path())
        }
        Some("remove-from-path") => {
            shell::attach_parent_console();
            Some(shell::remove_from_user_path())
        }
        Some(iqleb_shell_ext::identity::CONVERT_SILENT_VERB) => {
            shell::attach_parent_console();
            if shell::convert_silent(&args[1..]) {
                Some(0)
            } else {
                Some(1)
            }
        }
        Some(iqleb_shell_ext::identity::OPEN_IN_EXCEL_VERB) => {
            shell::attach_parent_console();
            shell::open_in_excel(&args[1..])
        }
        _ => None,
    }
}

#[cfg(feature = "ts-export")]
pub(crate) const TAURI_COMMANDS: &[&str] = &[
    "inspect_file",
    "convert_file",
    "cancel_conversion",
    "convert_sheets",
    "estimate_pdf_pages",
    "convert_frames",
    "convert_slides",
    "convert_members",
    "convert_combined_pdf",
    "open_output_path",
    "reveal_output_path",
    "load_settings",
    "save_settings",
    "file_sizes",
    "icon_fits",
    "image_thumbnail",
    "plan_video",
    "plan_output",
    "plan_pdf_pages",
    "plan_split",
    "choose_output_folder",
    "app_info",
    "take_launch_paths",
    "take_launch_result",
    "third_party_notices",
    "load_history",
    "clear_history",
    "remove_history_entries",
    "open_source_path",
    "reveal_source_path",
    "choose_app_for_path",
    "plan_folder",
    "path_kinds",
    "convert_plan",
    "announce",
    "open_update_page",
    "finder_menu_status",
    "set_finder_menu",
];

#[cfg(feature = "ts-export")]
pub(crate) const TAURI_EVENTS: &[&str] = &[
    "convert-progress",
    "batch-file-done",
    "plan-file-started",
    "history-changed",
    "launch-paths-changed",
];

fn launch_result() -> Option<LaunchResult> {
    #[cfg(windows)]
    return shell::take_result_to_show();
    #[cfg(not(windows))]
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    if let Some(code) =
        shell_common::refuse_without_webview(tauri::webview_version(), &shell::SystemNotifier)
    {
        std::process::exit(code);
    }
    iqleb_core::rich_content::emit_diagnostic_reasons();
    #[cfg(target_os = "macos")]
    open_files::raise_limit();
    #[cfg(windows)]
    shell_common::heal_menu(&shell::SystemMenu, packaged_menu::is_windows_11());
    #[cfg(windows)]
    shell::alert_when_the_start_fails();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(KnownOutputs::default())
        .manage(KnownInputs::default())
        .manage(KnownFolders::default())
        .manage(ActiveConversions::default())
        .manage(NormalBounds::default())
        .manage(LaunchPaths::from_args(std::env::args_os().skip(1)))
        .manage(LaunchedResult::new(launch_result()))
        .setup(|app| {
            #[cfg(windows)]
            shell::mark_started();
            restore_window(app.handle());
            finder_menu::refresh_on_start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
                track_window_bounds(window)
            }
            tauri::WindowEvent::CloseRequested { api: _api, .. } => {
                persist_window_state(window);
                #[cfg(target_os = "macos")]
                macos::hide_instead_of_close(window, _api);
            }
            tauri::WindowEvent::ThemeChanged(theme) => follow_theme(window, *theme),
            #[cfg(windows)]
            tauri::WindowEvent::Focused(in_page) => keyboard::follow(window, *in_page),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            inspect_file,
            convert_file,
            cancel_conversion,
            convert_sheets,
            estimate_pdf_pages,
            convert_frames,
            convert_slides,
            convert_members,
            convert_combined_pdf,
            open_output_path,
            reveal_output_path,
            load_settings,
            save_settings,
            file_sizes,
            icon_fits,
            image_thumbnail,
            plan_video,
            plan_output,
            plan_pdf_pages,
            plan_split,
            choose_output_folder,
            app_info,
            take_launch_paths,
            take_launch_result,
            third_party_notices,
            load_history,
            clear_history,
            remove_history_entries,
            open_source_path,
            reveal_source_path,
            choose_app_for_path,
            plan_folder,
            path_kinds,
            convert_plan,
            announce,
            open_update_page,
            finder_menu_status,
            set_finder_menu
        ])
        .build(app_context())
        .expect("error while running tauri application")
        .run(|app, event| {
            persist_at_exit(app, &event);
            if matches!(event, tauri::RunEvent::Exit) {
                iqleb_core::remove_live_claims();
            }
            #[cfg(target_os = "macos")]
            macos::follow_finder_and_dock(app, &event);
        });
}
