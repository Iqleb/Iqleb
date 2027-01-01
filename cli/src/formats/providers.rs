use std::collections::BTreeMap;

use iqleb_addons::{Manifest, Status};
use iqleb_core::{addons_unavailable, AddonRoute};
use serde::Serialize;

use super::AddonCapability;
use crate::output::{diagnostic, out};

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddonProvider {
    pub(crate) kind: &'static str,
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
}

#[derive(Default)]
pub(crate) struct Claims {
    ids: BTreeMap<String, Vec<String>>,
    enabled: Vec<Manifest>,
}

pub(crate) fn claims() -> Claims {
    if addons_unavailable().is_some() {
        return Claims::default();
    }
    read_claims().unwrap_or_else(|message| {
        diagnostic(format_args!("{message}"));
        Claims::default()
    })
}

fn read_claims() -> Result<Claims, String> {
    let Some(store) = crate::addon::open_store_if_on()? else {
        return Ok(Claims::default());
    };
    let sheets = store.list().map_err(|error| error.to_string())?;
    Ok(Claims {
        ids: store.claims().map_err(|error| error.to_string())?,
        enabled: sheets
            .into_iter()
            .filter(|sheet| sheet.status == Status::Enabled)
            .filter_map(|sheet| sheet.manifest)
            .collect(),
    })
}

pub(crate) fn providers(route: &AddonRoute, claims: &Claims) -> Vec<AddonProvider> {
    let key = format!("{}:{}", route.input, route.output);
    let ids = claims.ids.get(&key).map_or(&[][..], Vec::as_slice);
    ids.iter()
        .map(|id| {
            let manifest = claims.enabled.iter().find(|manifest| manifest.id == *id)?;
            Some(AddonProvider {
                kind: "addon",
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
            })
        })
        .collect::<Option<_>>()
        .unwrap_or_default()
}

pub(crate) fn render(routes: &[AddonCapability]) {
    let mut addons: Vec<&AddonProvider> =
        routes.iter().flat_map(|route| &route.providers).collect();
    addons.sort_by(|a, b| a.id.cmp(&b.id));
    addons.dedup();
    for addon in addons {
        let title = format!("{} {} (add-on '{}'):", addon.name, addon.version, addon.id);
        let own = routes
            .iter()
            .filter(|route| route.providers.contains(addon));
        section(&title, own, " (add-on)");
    }
    section(
        "Needs an add-on that you install yourself (see 'iqleb addons'):",
        routes.iter().filter(|route| route.providers.is_empty()),
        "",
    );
}

fn section<'a>(title: &str, routes: impl Iterator<Item = &'a AddonCapability>, label: &str) {
    let mut targets = BTreeMap::<&str, Vec<String>>::new();
    for route in routes {
        let outputs = targets.entry(route.input).or_default();
        outputs.push(format!("{}{label}", route.output));
    }
    if targets.is_empty() {
        return;
    }
    out(format_args!(""));
    out(format_args!("{title}"));
    for (input, outputs) in targets {
        let input = format!("{input}:");
        out(format_args!("  {input:<14} to {}", outputs.join(", ")));
    }
}
