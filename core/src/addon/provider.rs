use std::path::PathBuf;

use iqleb_addon_runner::Program;
use iqleb_addons::Enabled;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Provider {
    BuiltIn,
    #[serde(rename_all = "camelCase")]
    Addon {
        id: String,
        name: String,
        version: String,
        fingerprint: String,
        protocol: u32,
        sandbox: &'static str,
        deterministic: bool,
        program: Option<Box<AddonProgram>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonProgram {
    pub name: String,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub sha256: Option<String>,
}

impl Provider {
    pub fn of(addon: &Enabled) -> Self {
        let manifest = &addon.manifest;
        Provider::Addon {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            fingerprint: addon.fingerprint.clone(),
            protocol: 1,
            sandbox: iqleb_addon_runner::SANDBOX_NAME,
            deterministic: manifest.deterministic,
            program: manifest.program.as_ref().map(|program| {
                Box::new(AddonProgram {
                    name: program.name.clone(),
                    path: addon.program.clone(),
                    version: None,
                    sha256: None,
                })
            }),
        }
    }

    pub(super) fn confirm(&mut self, found: &Program) {
        if let Provider::Addon {
            program: Some(program),
            ..
        } = self
        {
            program.version = Some(found.version.clone());
            program.sha256 = Some(found.fingerprint.clone());
        }
    }
}
