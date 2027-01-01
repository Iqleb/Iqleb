#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if let Some(code) = iqleb_app_lib::handle_shell_cli() {
        std::process::exit(code);
    }
    iqleb_app_lib::run()
}
