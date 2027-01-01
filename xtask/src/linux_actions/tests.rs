use super::*;
use iqleb_formats::INPUT_EXTENSIONS;

mod beta_labels;
mod desktop_entry;
mod kde;
mod microdvd_target;
mod nautilus;
mod out_dir;
mod prune;
mod shell_exclusion;
mod targets_table;
mod thunar;
mod write_all;

fn thunar_actions(target: OutputFormat) -> Vec<String> {
    let to = if target == OutputFormat::DelimitedText {
        "delimited-text"
    } else {
        target.extension()
    };
    let ids = [
        format!("<unique-id>com.iqleb.desktop.convert.{to}</unique-id>"),
        format!("<unique-id>com.iqleb.desktop.convert.{to}-beta</unique-id>"),
    ];
    xfce_fragment()
        .split("<action>")
        .filter(|action| ids.iter().any(|id| action.contains(id)))
        .map(str::to_string)
        .collect()
}

fn thunar_action(target: OutputFormat, beta: bool) -> String {
    let word = menu_word_for(target, beta);
    thunar_actions(target)
        .into_iter()
        .find(|action| action.contains(&format!("▸ to {word}</name>")))
        .unwrap_or_else(|| panic!("the Thunar fragment has no {target:?} action for beta={beta}"))
}

fn thunar_patterns(action: &str) -> Vec<String> {
    action
        .split_once("<patterns>")
        .and_then(|(_, rest)| rest.split_once("</patterns>"))
        .expect("every Thunar action has <patterns>")
        .0
        .split(';')
        .map(str::to_string)
        .collect()
}

fn service_menu_mimetypes_of(desktop: &str) -> Vec<String> {
    desktop
        .lines()
        .find_map(|l| l.strip_prefix("MimeType="))
        .expect("every service menu declares MimeType=")
        .split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn service_menu_mimetypes(target: OutputFormat) -> Vec<String> {
    kde_service_menus(target)
        .iter()
        .flat_map(|(_, desktop)| service_menu_mimetypes_of(desktop))
        .collect()
}

#[cfg(target_os = "linux")]
fn stub_programs() -> tempfile::TempDir {
    let bin = tempfile::tempdir().unwrap();
    crate::exec_ready::write_executable(
        &bin.path().join("notify-send"),
        "#!/bin/sh\nprintf '%s\\n' \"$*\"\n",
    );
    bin
}

#[cfg(target_os = "linux")]
fn run_nautilus_script(bin: &Path, target: OutputFormat, files: &str) -> (bool, String) {
    let output = std::process::Command::new("bash")
        .arg("-c")
        .arg(nautilus_script(target))
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS", files)
        .output()
        .expect("run bash");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

fn is_image(ext: &str) -> bool {
    InputFormat::from_extension(ext)
        .is_some_and(|input| input.family() == iqleb_formats::Family::Image)
}

fn offered_only_on_images(output: OutputFormat) -> bool {
    extensions_offering(output).into_iter().all(is_image)
}

fn extensions_in_the_target_format(target: OutputFormat) -> Vec<&'static str> {
    INPUT_EXTENSIONS
        .iter()
        .copied()
        .filter(|ext| OutputFormat::from_extension(ext) == Some(target))
        .collect()
}
