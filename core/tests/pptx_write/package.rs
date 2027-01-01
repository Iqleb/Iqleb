use std::collections::BTreeSet;

use super::support::{corpus, part_text, parts, read, written};

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8 part")
}

fn targets(relationships: &str) -> Vec<(String, bool)> {
    relationships
        .split("<Relationship ")
        .skip(1)
        .map(|entry| {
            let target = entry
                .split("Target=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .expect("target");
            (target.to_owned(), entry.contains("TargetMode=\"External\""))
        })
        .collect()
}

fn resolve(source: &str, target: &str) -> String {
    let mut segments: Vec<&str> = match target.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => source
            .rsplit_once('/')
            .map_or(Vec::new(), |(directory, _)| directory.split('/').collect()),
    };
    for segment in target.trim_start_matches('/').split('/') {
        match segment {
            ".." => {
                segments.pop();
            }
            "." => {}
            other => segments.push(other),
        }
    }
    segments.join("/")
}

#[test]
fn every_relationship_target_exists_and_every_part_has_a_content_type() {
    for deck in corpus() {
        let (_directory, _, bytes) = written(&read(&deck));
        let parts = parts(&bytes);
        let names: BTreeSet<&str> = parts.iter().map(|(name, _)| name.as_str()).collect();
        let types = part_text(&parts, "[Content_Types].xml");
        for (name, content) in &parts {
            if name.ends_with(".rels") {
                let source = if name == "_rels/.rels" {
                    String::new()
                } else {
                    let (directory, file) = name.rsplit_once("/_rels/").expect("rels directory");
                    format!("{directory}/{}", file.trim_end_matches(".rels"))
                };
                for (target, external) in targets(&text(content)) {
                    if !external {
                        let resolved = resolve(&source, &target);
                        assert!(
                            names.contains(resolved.as_str()),
                            "{deck:?}: {name} -> {resolved}"
                        );
                    }
                }
            }
            if name != "[Content_Types].xml" {
                let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
                assert!(
                    types.contains(&format!("PartName=\"/{name}\""))
                        || types.contains(&format!("Extension=\"{extension}\"")),
                    "{deck:?}: no content type for {name}"
                );
            }
        }
    }
}

#[test]
fn part_order_is_fixed_and_timestamps_are_constant() {
    let (_directory, _, bytes) = written(&read(&corpus()[0]));
    let names: Vec<String> = parts(&bytes).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names[0], "[Content_Types].xml");
    assert_eq!(names[1], "_rels/.rels");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).unwrap();
        let modified = entry.last_modified().expect("timestamp");
        assert_eq!(
            (modified.year(), modified.month(), modified.day()),
            (1980, 1, 1)
        );
    }
}

#[test]
fn fonts_are_referenced_by_name_and_never_embedded() {
    for deck in corpus() {
        let (_directory, _, bytes) = written(&read(&deck));
        let parts = parts(&bytes);
        for (name, _) in &parts {
            assert!(
                !name.starts_with("ppt/fonts/") && !name.ends_with(".fntdata"),
                "{deck:?}: {name}"
            );
        }
        assert!(!part_text(&parts, "ppt/presentation.xml").contains("embeddedFont"));
    }
}

#[test]
fn every_entry_names_the_unix_host_on_any_build_host() {
    let (_directory, path, _) = written(&read(&corpus()[0]));
    crate::common::zip_hosts::assert_every_entry_names_the_unix_host(&path);
}
