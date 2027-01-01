use std::path::PathBuf;

use crate::packaged_menu::is_another_copy;
use iqleb_formats::{
    menu_label_for, shell_input_extensions, InputFormat, OutputFormat, COMPRESSION_EXTENSIONS,
    DECOMPRESSED_INPUT_EXTENSIONS, SHELL_EXCLUDED_EXTENSIONS,
};
use iqleb_shell_ext::identity::{
    CONVERT_SILENT_VERB, CONVERT_TO_FLAG, MENU_TITLE, OPEN_IN_EXCEL_TITLE, OPEN_IN_EXCEL_VERB,
};
use iqleb_shell_ext::menu::{offers, opens_in_excel};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

fn ext_key_path(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\.{ext}")
}

fn shell_key_path(ext: &str) -> String {
    format!(r"{}\shell", ext_key_path(ext))
}

fn base_key_path(ext: &str) -> String {
    format!(r"{}\ConvertWithIqleb", shell_key_path(ext))
}

fn open_in_excel_path(ext: &str) -> String {
    format!(r"{}\shell\00OpenInExcel", base_key_path(ext))
}

fn probe_command_path() -> String {
    format!(r"{}\command", open_in_excel_path("parquet"))
}

fn delete_verb(hkcu: &RegKey, ext: &str) -> std::io::Result<bool> {
    match hkcu.delete_subkey_all(base_key_path(ext)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn remove_verb_if_present(hkcu: &RegKey, ext: &str) -> std::io::Result<bool> {
    let removed = delete_verb(hkcu, ext)?;
    if removed && delete_if_empty(hkcu, &shell_key_path(ext)) {
        delete_if_empty(hkcu, &ext_key_path(ext));
    }
    Ok(removed)
}

pub(super) fn delete_if_empty(hkcu: &RegKey, path: &str) -> bool {
    hkcu.open_subkey(path)
        .is_ok_and(|key| key.enum_keys().next().is_none() && key.enum_values().next().is_none())
        && hkcu.delete_subkey(path).is_ok()
}

fn compressed_applies_to(wrapper: &str, to: Option<OutputFormat>) -> String {
    applies_to(wrapper, |input| to.is_none_or(|to| offers(input, to)))
}

fn compressed_opens_in_excel(wrapper: &str) -> String {
    applies_to(wrapper, |input| opens_in_excel(&[input]))
}

fn applies_to(wrapper: &str, admits: impl Fn(InputFormat) -> bool) -> String {
    DECOMPRESSED_INPUT_EXTENSIONS
        .iter()
        .filter(|ext| InputFormat::from_extension(ext).is_some_and(&admits))
        .map(|ext| format!(r#"System.FileName:~>".{ext}.{wrapper}""#))
        .collect::<Vec<_>>()
        .join(" OR ")
}

fn menu_inputs(ext: &str, to: OutputFormat) -> Vec<InputFormat> {
    let own = |ext: &&str| InputFormat::from_extension(ext).filter(|input| offers(*input, to));
    if COMPRESSION_EXTENSIONS.contains(&ext) {
        DECOMPRESSED_INPUT_EXTENSIONS
            .iter()
            .filter_map(own)
            .collect()
    } else {
        own(&ext).into_iter().collect()
    }
}

fn outputs_for_extension(ext: &str) -> Vec<OutputFormat> {
    OutputFormat::ALL
        .into_iter()
        .filter(|&to| !menu_inputs(ext, to).is_empty())
        .collect()
}

pub fn register() -> std::io::Result<usize> {
    let exe = std::env::current_exe()?;
    let exe_str = exe.display().to_string();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut registered = 0usize;

    for ext in SHELL_EXCLUDED_EXTENSIONS {
        remove_verb_if_present(&hkcu, ext)?;
    }

    for ext in shell_input_extensions().chain(COMPRESSION_EXTENSIONS.iter().copied()) {
        let outputs = outputs_for_extension(ext);
        let compressed = COMPRESSION_EXTENSIONS.contains(&ext);

        if outputs.is_empty() {
            remove_verb_if_present(&hkcu, ext)?;
            continue;
        }

        let (shell_key, _) = hkcu.create_subkey(shell_key_path(ext))?;
        delete_verb(&hkcu, ext)?;

        let (verb_key, _) = shell_key.create_subkey("ConvertWithIqleb")?;
        verb_key.set_value("MUIVerb", &MENU_TITLE)?;
        verb_key.set_value("SubCommands", &"")?;
        verb_key.set_value("Icon", &format!("\"{exe_str}\",0"))?;
        if compressed {
            verb_key.set_value("AppliesTo", &compressed_applies_to(ext, None))?;
        }

        let (inner_shell_key, _) = verb_key.create_subkey("shell")?;
        if compressed || InputFormat::from_extension(ext).is_some_and(|i| opens_in_excel(&[i])) {
            let (excel_key, _) = hkcu.create_subkey(open_in_excel_path(ext))?;
            excel_key.set_value("MUIVerb", &OPEN_IN_EXCEL_TITLE)?;
            excel_key.set_value("MultiSelectModel", &"Single")?;
            if compressed {
                excel_key.set_value("AppliesTo", &compressed_opens_in_excel(ext))?;
            }
            let (cmd_key, _) = excel_key.create_subkey("command")?;
            cmd_key.set_value("", &format!("\"{exe_str}\" {OPEN_IN_EXCEL_VERB} \"%1\""))?;
        }
        for (index, &to) in outputs.iter().enumerate() {
            let (fmt_key, _) =
                inner_shell_key.create_subkey(format!("{:02}To{}", index + 1, to.token()))?;
            fmt_key.set_value(
                "MUIVerb",
                &menu_label_for(&menu_inputs(ext, to), to).as_ref(),
            )?;
            if compressed {
                fmt_key.set_value("AppliesTo", &compressed_applies_to(ext, Some(to)))?;
            }
            let (cmd_key, _) = fmt_key.create_subkey("command")?;
            cmd_key.set_value(
                "",
                &format!(
                    "\"{exe_str}\" {CONVERT_SILENT_VERB} \"%1\" {CONVERT_TO_FLAG} {}",
                    to.token()
                ),
            )?;
        }
        registered += 1;
    }
    Ok(registered)
}

pub fn self_heal_if_needed() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if !hkcu_verbs_present() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_str = exe.display().to_string();
    let current_command = |path| {
        hkcu.open_subkey(path)
            .and_then(|key| key.get_value::<String, _>(""))
            .is_ok_and(|command| command.starts_with(&format!("\"{exe_str}\" ")))
    };
    let wrappers_current = COMPRESSION_EXTENSIONS.iter().all(|ext| {
        let Ok(verb) = hkcu.open_subkey(base_key_path(ext)) else {
            return false;
        };
        verb.get_value::<String, _>("AppliesTo")
            .is_ok_and(|filter| filter == compressed_applies_to(ext, None))
            && current_command(format!(r"{}\command", open_in_excel_path(ext)))
            && outputs_for_extension(ext)
                .iter()
                .enumerate()
                .all(|(index, &to)| {
                    let path = format!(
                        r"{}\shell\{:02}To{}",
                        base_key_path(ext),
                        index + 1,
                        to.token()
                    );
                    hkcu.open_subkey(&path)
                        .and_then(|key| key.get_value::<String, _>("AppliesTo"))
                        .is_ok_and(|filter| filter == compressed_applies_to(ext, Some(to)))
                        && current_command(format!(r"{path}\command"))
                })
    });
    if !current_command(probe_command_path()) || !wrappers_current {
        let _ = register();
    }
}

pub fn hkcu_verbs_present() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    shell_input_extensions()
        .chain(COMPRESSION_EXTENSIONS.iter().copied())
        .any(|ext| hkcu.open_subkey(base_key_path(ext)).is_ok())
}

pub fn verbs_name_only_other_copies() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let existing: Vec<PathBuf> = shell_input_extensions()
        .chain(COMPRESSION_EXTENSIONS.iter().copied())
        .filter_map(|ext| hkcu.open_subkey(base_key_path(ext)).ok())
        .filter_map(|key| key.get_value::<String, _>("Icon").ok())
        .filter_map(|icon| Some(PathBuf::from(icon.strip_prefix('"')?.split_once('"')?.0)))
        .filter(|exe| exe.exists())
        .collect();
    !existing.is_empty() && existing.iter().all(|exe| is_another_copy(exe))
}

pub fn unregister() -> std::io::Result<usize> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut unregistered = 0usize;
    let mut outcome = Ok(());
    for ext in shell_input_extensions()
        .chain(COMPRESSION_EXTENSIONS.iter().copied())
        .chain(SHELL_EXCLUDED_EXTENSIONS.iter().copied())
    {
        match remove_verb_if_present(&hkcu, ext) {
            Ok(removed) => unregistered += usize::from(removed),
            Err(e) => outcome = Err(e),
        }
    }
    outcome.map(|()| unregistered)
}

#[cfg(test)]
mod access_tests;
#[cfg(test)]
pub(super) use tests::HkcuSandbox;
#[cfg(test)]
mod open_in_excel_tests;
#[cfg(test)]
mod stale_ts_tests;
#[cfg(test)]
pub(super) mod tests;
#[cfg(test)]
mod txt_tests;
