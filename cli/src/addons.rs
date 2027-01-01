use std::io::Write;
use std::path::Path;

use iqleb_addons::{clean, escape, Sheet, Status, Store, StoreError};
use iqleb_cli::addons_args::AddonsCommand;
use iqleb_core::{addon_input, addons_unavailable, check_addon, KitResult, ADDON_ROUTES};
use serde_json::{json, Value};

use crate::convert::{cancel_on_interrupt, CANCELLATION};
use crate::output::out;

const WIDTH: usize = 80;

pub(crate) fn run(command: AddonsCommand) -> Result<(), String> {
    let store = Store::open_default().map_err(text)?;
    match command {
        AddonsCommand::On => {
            store.set_on(true).map_err(text)?;
            out(format_args!(
                "Add-ons are on. Unpack an add-on into its own folder in {}, then run 'iqleb addons list'.",
                store.folder().display()
            ));
            tell_when_unavailable();
        }
        AddonsCommand::Off => {
            store.set_on(false).map_err(text)?;
            out(format_args!("Add-ons are off."));
        }
        AddonsCommand::List { json } => list(&store, json)?,
        AddonsCommand::Show { id, json } => {
            let sheet = store.show(&id).map_err(text)?;
            if json {
                print_json(&sheet_json(&sheet))?;
            } else {
                print_sheet(&sheet);
            }
        }
        AddonsCommand::Enable { id, program } => {
            let sheet = store.show(&id).map_err(text)?;
            print_sheet(&sheet);
            store.check(&sheet, program.as_deref()).map_err(text)?;
            if let Some(program) = &program {
                line("Program to run", &escape(&program.display().to_string()));
            }
            out(format_args!(
                "Iqleb has not checked what this add-on does. Enable it only if you trust its publisher."
            ));
            confirm("Enable this add-on?")?;
            store.enable(&sheet, program.as_deref()).map_err(text)?;
            out(format_args!("'{id}' is enabled."));
            tell_when_unavailable();
        }
        AddonsCommand::Check {
            folder,
            samples,
            program,
            json,
        } => {
            if !store.is_on().map_err(text)? {
                return Err(StoreError::Off.to_string());
            }
            check(&folder, &samples, program.as_deref(), json)?;
        }
        AddonsCommand::Disable { id } => {
            store.disable(&id).map_err(text)?;
            out(format_args!(
                "'{id}' is disabled. Its files are still there."
            ));
        }
        AddonsCommand::Remove { id } => {
            let folder = store.removable(&id).map_err(text)?;
            confirm(&format!(
                "Delete the folder {} and everything in it?",
                folder.display()
            ))?;
            store.remove(&id).map_err(text)?;
            out(format_args!("'{id}' is removed."));
        }
        AddonsCommand::Prefer { id, route } => {
            let (input, output) = known_route(&route)?;
            store.prefer(&id, input, output).map_err(text)?;
            out(format_args!("'{id}' now converts {input} to {output}."));
        }
    }
    Ok(())
}

fn check(folder: &Path, samples: &Path, program: Option<&Path>, json: bool) -> Result<(), String> {
    cancel_on_interrupt();
    let mut found = Vec::new();
    check_addon(folder, program, samples, &CANCELLATION, &mut |check| {
        if !json {
            let result = match check.result {
                KitResult::Pass => "pass",
                KitResult::Warn => "warn",
                KitResult::Fail => "FAIL",
            };
            let sample = check.sample.as_deref().and_then(Path::file_name);
            let parts = [
                check.route.clone(),
                sample.map(|name| name.to_string_lossy().into_owned()),
                check.reason.clone(),
            ];
            let parts: Vec<_> = parts.into_iter().flatten().collect();
            wrapped(
                &format!("{result}  {:<22}", check.check),
                28,
                &clean(&parts.join("  ")),
            );
        }
        found.push(check);
    });
    if CANCELLATION.is_cancelled() {
        return Err("The check was cancelled.".to_string());
    }
    let failed = found
        .iter()
        .filter(|check| check.result == KitResult::Fail)
        .count();
    if json {
        print_json(&json!({ "schemaVersion": 1, "passed": failed == 0, "checks": found }))?;
    }
    match failed {
        0 => Ok(()),
        1 => Err("1 check failed.".to_string()),
        _ => Err(format!("{failed} checks failed.")),
    }
}

fn tell_when_unavailable() {
    if let Some(reason) = addons_unavailable() {
        out(format_args!(
            "No add-on can run on this computer: {reason}."
        ));
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn known_route(route: &str) -> Result<(&'static str, &'static str), String> {
    route
        .split_once(':')
        .and_then(|(input, output)| {
            let input = addon_input(input).map_or(input, |format| format.token);
            ADDON_ROUTES
                .iter()
                .find(|route| route.input == input && route.output == output)
        })
        .map(|route| (route.input, route.output))
        .ok_or_else(|| {
            format!(
                "'{}' is not a conversion an add-on can do. Write it as heic:png; 'iqleb formats' lists them.",
                clean(route)
            )
        })
}

fn confirm(question: &str) -> Result<(), String> {
    eprint!("{question} Type yes: ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|error| format!("Could not read the answer: {error}. Nothing was changed."))?;
    if answer.trim() == "yes" {
        Ok(())
    } else {
        Err("Nothing was changed.".to_string())
    }
}

fn list(store: &Store, json: bool) -> Result<(), String> {
    let on = store.is_on().map_err(text)?;
    let sheets = if on {
        store.list().map_err(text)?
    } else {
        Vec::new()
    };
    let folder = store.folder().display().to_string();
    if json {
        return print_json(&json!({
            "schemaVersion": 1,
            "on": on,
            "unavailable": addons_unavailable(),
            "folder": folder,
            "addons": sheets.iter().map(sheet_json).collect::<Vec<_>>(),
        }));
    }
    if !on {
        out(format_args!(
            "Add-ons are off. Turn them on with 'iqleb addons on'."
        ));
    } else if sheets.is_empty() {
        out(format_args!("There is no add-on in {folder}."));
    }
    tell_when_unavailable();
    for sheet in &sheets {
        let name = match &sheet.manifest {
            Some(manifest) => format!("{} {}", manifest.name, manifest.version),
            None => String::new(),
        };
        let (status, reason) = status_words(&sheet.status);
        let label = format!("{}  [{status}]  ", sheet.folder);
        wrapped(&label, 4, &[&name, reason.unwrap_or_default()].join("  "));
    }
    Ok(())
}

fn status_words(status: &Status) -> (&'static str, Option<&str>) {
    match status {
        Status::Detected => ("detected", None),
        Status::Enabled => ("enabled", None),
        Status::Changed => (
            "changed",
            Some("its files changed after it was enabled, so it is not used"),
        ),
        Status::NotForThisComputer => ("not-for-this-computer", None),
        Status::NeedsNewerIqleb => ("needs-newer-iqleb", None),
        Status::NeedsNewerAddon => ("needs-newer-addon", None),
        Status::Invalid(reason) => ("invalid", Some(reason)),
    }
}

fn print_json(value: &Value) -> Result<(), String> {
    let rendered = serde_json::to_string_pretty(value).map_err(text)?;
    out(format_args!("{}", escape(&rendered)));
    Ok(())
}

fn sheet_json(sheet: &Sheet) -> Value {
    let (status, reason) = status_words(&sheet.status);
    let mut value = json!({ "id": sheet.folder, "status": status, "reason": reason });
    if let Some(manifest) = &sheet.manifest {
        let program = manifest.program.as_ref().map(|program| {
            json!({
                "name": program.name,
                "purpose": program.purpose,
                "versionArgs": program.version_args.iter().map(|argument| clean(argument)).collect::<Vec<_>>(),
                "path": sheet.program,
            })
        });
        let details = json!({
            "name": manifest.name,
            "version": manifest.version,
            "publisher": manifest.publisher,
            "homepage": manifest.homepage,
            "licence": manifest.licence,
            "patentNote": manifest.patent_note,
            "network": false,
            "program": program,
            "routes": manifest.used_routes().map(|(_, route)| route_name(route)).collect::<Vec<_>>(),
            "unusedRoutes": manifest.unused_routes().map(|route| format!("{}:{}", route.input, route.output)).collect::<Vec<_>>(),
            "preferredFor": sheet.preferred,
            "sha256": sheet.fingerprint,
        });
        if let (Value::Object(value), Value::Object(details)) = (&mut value, details) {
            value.extend(details);
        }
    }
    value
}

fn route_name(route: &iqleb_core::AddonRoute) -> String {
    format!("{}:{}", route.input, route.output)
}

fn line(label: &str, value: &str) {
    wrapped(&format!("{:<16}", format!("{label}:")), 16, &clean(value));
}

fn wrapped(label: &str, indent: usize, value: &str) {
    let mut line = label.to_string();
    let mut width = label.chars().count();
    for word in value.split_whitespace() {
        let columns: usize = word.chars().map(columns_of).sum();
        if width > indent && width + columns > WIDTH {
            out(format_args!("{}", line.trim_end()));
            line = " ".repeat(indent);
            width = indent;
        }
        for character in word.chars() {
            if width + columns_of(character) > WIDTH {
                out(format_args!("{line}"));
                line = " ".repeat(indent);
                width = indent;
            }
            line.push(character);
            width += columns_of(character);
        }
        if width < WIDTH {
            line.push(' ');
            width += 1;
        }
    }
    out(format_args!("{}", line.trim_end()));
}

fn columns_of(character: char) -> usize {
    if character.is_ascii() {
        1
    } else {
        2
    }
}

fn print_sheet(sheet: &Sheet) {
    let (status, reason) = status_words(&sheet.status);
    line("Add-on", &sheet.folder);
    line("Status", status);
    if let Some(reason) = reason {
        line("Reason", reason);
    }
    let Some(manifest) = &sheet.manifest else {
        return;
    };
    line("Name", &manifest.name);
    line("Version", &manifest.version);
    line("Publisher", &manifest.publisher);
    if let Some(homepage) = &manifest.homepage {
        line("Homepage", homepage);
    }
    line("Licence", &manifest.licence);
    line("Patent note", &manifest.patent_note);
    line("Network", "never");
    match &manifest.program {
        None => line("Other program", "none"),
        Some(program) => {
            line("Other program", &program.name);
            line("Used for", &program.purpose);
            line("Version check", &format!("{:?}", program.version_args));
            if let Some(path) = &sheet.program {
                line("Program path", &escape(&path.display().to_string()));
            }
        }
    }
    let routes: Vec<_> = manifest
        .used_routes()
        .map(|(_, route)| route_name(route))
        .collect();
    line("Converts", &routes.join(", "));
    let unused: Vec<_> = manifest
        .unused_routes()
        .map(|route| format!("{}:{}", route.input, route.output))
        .collect();
    if !unused.is_empty() {
        let shown = &unused[..unused.len().min(8)];
        let more = match unused.len() - shown.len() {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        line("Not used", &format!("{}{more}", shown.join(", ")));
    }
    if !sheet.preferred.is_empty() {
        line("Preferred for", &sheet.preferred.join(", "));
    }
    if let Some(fingerprint) = &sheet.fingerprint {
        line("SHA-256", fingerprint);
    }
}
