use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use super::error::ModelError;
use super::limits::{Cancel, ModelLimits};
use super::text::{plain, raw_lines};
use super::{used_materials, Material, Model};

pub(super) fn sibling_name_is_safe(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && !name.contains(char::is_control)
        && !name.starts_with('.')
}

pub fn attach_material_library(
    model: &mut Model,
    read: impl FnOnce(&str) -> Result<Option<Vec<u8>>, ModelError>,
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<(), ModelError> {
    let Some(name) = model.material_library.clone() else {
        return Ok(());
    };
    if !sibling_name_is_safe(&name) {
        model.drop_feature("material library with an unsafe name", 1);
        return Ok(());
    }
    let bytes = match read(&name) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            model.drop_feature("material library that was not found", 1);
            return Ok(());
        }
        Err(ModelError::Io(_)) => {
            model.drop_feature("material library that could not be read", 1);
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    parse(model, &bytes, limits, cancel)
}

fn parse(
    model: &mut Model,
    data: &[u8],
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<(), ModelError> {
    let used = used_materials(model);
    let positions: HashMap<String, usize> = model
        .materials
        .iter()
        .enumerate()
        .filter(|(at, _)| used.contains(&(*at as u32)))
        .map(|(at, material)| (material.name.clone(), at))
        .collect();
    let mut current: Option<usize> = None;
    let mut unused = false;
    let mut ignored = 0u64;
    let mut unsafe_textures = 0u64;
    let mut textures = HashSet::new();
    for item in raw_lines(data, limits) {
        let (number, raw) = item?;
        cancel.tick(number)?;
        let line = String::from_utf8_lossy(raw);
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let readable = std::str::from_utf8(raw).is_ok();
        let mut words = line.split_ascii_whitespace();
        let keyword = words.next().unwrap_or("");
        let values: Vec<&str> = words.collect();
        if keyword.eq_ignore_ascii_case("newmtl") {
            let name = line[keyword.len()..].trim();
            current = positions.get(name).copied().filter(|_| readable);
            unused = readable && current.is_none();
            ignored += u64::from(!readable);
            continue;
        }
        if unused {
            continue;
        }
        ignored += u64::from(!readable);
        let Some(at) = current.filter(|_| readable) else {
            continue;
        };
        let material = &mut model.materials[at];
        match keyword.to_ascii_lowercase().as_str() {
            "kd" => {
                let Some(rgb) = numbers::<3>(&values) else {
                    ignored += 1;
                    continue;
                };
                let alpha = material.color.map_or(1.0, |c| c[3]);
                material.color = Some([rgb[0], rgb[1], rgb[2], alpha]);
            }
            "d" => {
                let Some([alpha]) = numbers(&values) else {
                    ignored += 1;
                    continue;
                };
                let rgb = material.color.unwrap_or([1.0; 4]);
                material.color = Some([rgb[0], rgb[1], rgb[2], alpha]);
            }
            "map_kd" if !values.is_empty() => {
                let rest = line[keyword.len()..].trim();
                let file = if rest.starts_with('-') {
                    values[values.len() - 1]
                } else {
                    rest
                };
                if sibling_name_is_safe(file) {
                    textures.insert(file.to_owned());
                    limits.check_textures(textures.len())?;
                    material.texture = Some(file.to_owned());
                } else {
                    unsafe_textures += 1;
                }
            }
            _ => ignored += 1,
        }
    }
    model.drop_feature("material properties", ignored);
    model.drop_feature("texture with an unsafe name", unsafe_textures);
    Ok(())
}

fn numbers<const N: usize>(words: &[&str]) -> Option<[f32; N]> {
    let finite = |word: &&str| word.parse().ok().filter(|number: &f32| number.is_finite());
    let numbers: Option<Vec<f32>> = words.iter().map(finite).collect();
    numbers?.try_into().ok()
}

pub(super) fn write(model: &Model) -> String {
    let mut out = String::new();
    for Material {
        name,
        color,
        texture,
    } in model
        .materials
        .iter()
        .filter(|material| plain(&material.name))
    {
        let _ = writeln!(out, "newmtl {name}");
        if let Some([r, g, b, a]) = color {
            let _ = writeln!(out, "Kd {r} {g} {b}");
            if *a != 1.0 {
                let _ = writeln!(out, "d {a}");
            }
        }
        if let Some(file) = texture.as_deref().filter(|file| sibling_name_is_safe(file)) {
            let _ = writeln!(out, "map_Kd {file}");
        }
    }
    out
}
