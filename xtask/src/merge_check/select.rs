use std::collections::BTreeSet;
use std::path::Path;

pub(super) const MAX_MODULES: usize = 60;

pub(super) const INTEGRATION_TARGETS: &[&str] = &[
    "integration",
    "integration_archives",
    "integration_columnar",
    "integration_documents",
    "integration_markup",
    "integration_media",
    "integration_spreadsheets",
    "integration_text",
];

pub(super) const XTASK_TARGET: &str = "integration_xtask";

pub(super) const PROGRAM_BUILD_TARGET: &str = "program_starts";

pub(super) const SOURCE_TARGETS: &[SourceTargets] = &[
    SourceTargets {
        prefix: "core/src/write/",
        targets: &[
            "roundtrip_props",
            "ods_write_memory",
            "large_smoke",
            "long_row_memory",
            "parquet_streaming_memory",
            "arrow_ipc_footer_work",
        ],
        filters: &[],
    },
    SourceTargets {
        prefix: "core/src/read/",
        targets: &["roundtrip_props", "csv_column_types"],
        filters: &[
            "excel_streaming_memory::",
            "json_duplicate_keys::",
            "parquet_parallel::",
            "sqlite_tables::",
            "text_parallel_e2e_delimited::",
        ],
    },
];

pub(super) struct SourceTargets {
    pub(super) prefix: &'static str,
    pub(super) targets: &'static [&'static str],
    pub(super) filters: &'static [&'static str],
}

const READ_PREFIX: &str = "core/src/read/";

const FLOOR_TARGETS: &[&str] = &["roundtrip_props", "claim_sweep"];

const FLOOR_FILTERS: &[&str] = &[
    "cross_format::",
    "malformed_inputs::",
    "cancellation::",
    "declared_size_preflight::",
];

pub(super) const READER_TARGETS: &[SourceTargets] = &[
    SourceTargets {
        prefix: "core/src/read/parquet",
        targets: &["parquet_streaming_memory"],
        filters: &["parquet_"],
    },
    SourceTargets {
        prefix: "core/src/read/excel",
        targets: &["xlsx_sparse_wide_memory"],
        filters: &["excel_", "xls", "ods_"],
    },
    SourceTargets {
        prefix: "core/src/read/avro",
        targets: &[],
        filters: &["avro_"],
    },
    SourceTargets {
        prefix: "core/src/read/sqlite",
        targets: &["sqlite_database_files"],
        filters: &["sqlite_"],
    },
    SourceTargets {
        prefix: "core/src/read/arrow_ipc",
        targets: &["arrow_ipc_footer_work"],
        filters: &["arrow_ipc"],
    },
    SourceTargets {
        prefix: "core/src/read/orc",
        targets: &[],
        filters: &["orc_", "orc::"],
    },
    SourceTargets {
        prefix: "core/src/read/json",
        targets: &["jsonl_crlf_record_limit", "jsonl_wide_parallel"],
        filters: &["json_", "jsonl_", "json::"],
    },
    SourceTargets {
        prefix: "core/src/read/csv",
        targets: &[
            "csv_column_types",
            "csv_late_recovery_parallel",
            "csv_missing_markers",
            "csv_timestamp_range_parallel",
            "csv_header_columns_budget",
            "csv_header_columns_memory",
            "csv_header_names_memory",
            "csv_header_names_writer_copies",
        ],
        filters: &["csv_", "text_parallel_e2e_delimited::"],
    },
    SourceTargets {
        prefix: "core/src/rich_content/pdf",
        targets: &[],
        filters: &["pdf_"],
    },
];

const TEST_CRATES: &[&str] = &[
    "core",
    "cli",
    "core-formats",
    "iqleb-image",
    "addons",
    "addon-runner",
    "addon-author",
    "xtask",
];

const FILE_TARGET_CRATES: &[&str] = &["src-tauri", "src-tauri/shell-ext"];

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) modules: BTreeSet<String>,
    pub(super) units: BTreeSet<String>,
    pub(super) targets: BTreeSet<String>,
    pub(super) crates: BTreeSet<String>,
    pub(super) dependencies: bool,
}

impl Selection {
    pub(super) fn len(&self) -> usize {
        self.modules.len() + self.units.len() + self.targets.len() + self.crates.len()
    }
}

fn is_dependency_path(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    matches!(name, "Cargo.lock" | "Cargo.toml" | "rust-toolchain.toml")
        || path.starts_with(".cargo/config")
}

pub(super) fn select(
    paths: &[String],
    core_targets: &[String],
    image_targets: &[String],
    image_modules: &[String],
) -> Selection {
    let mut selection = Selection {
        dependencies: paths.iter().any(|path| is_dependency_path(path)),
        ..Selection::default()
    };
    for path in paths {
        let file_target = FILE_TARGET_CRATES.iter().find_map(|krate| {
            let rest = path.strip_prefix(krate)?.strip_prefix("/tests/")?;
            Some((krate, rest))
        });
        if let Some((krate, rest)) = file_target {
            match rest.strip_suffix(".rs").filter(|name| !name.contains('/')) {
                Some(name) => selection.targets.insert(name.to_string()),
                None => selection.crates.insert(krate.to_string()),
            };
            continue;
        }
        let parts: Vec<&str> = path.split('/').collect();
        if let [krate, "tests", rest @ ..] = parts.as_slice() {
            if TEST_CRATES.contains(krate)
                && (!path.ends_with(".rs") || rest.first() == Some(&"common"))
            {
                selection.crates.insert(krate.to_string());
                continue;
            }
        }
        if !path.ends_with(".rs") {
            continue;
        }
        match parts.as_slice() {
            [krate, "tests", rest @ ..] if TEST_CRATES.contains(krate) => {
                let name = rest[0].trim_end_matches(".rs");
                let targets = if *krate == "iqleb-image" {
                    image_targets
                } else {
                    core_targets
                };
                if *krate == "iqleb-image" && rest.len() > 1 {
                    selection.targets.extend(image_targets.iter().cloned());
                    selection.modules.extend(image_modules.iter().cloned());
                } else if name.starts_with("integration") {
                } else if name == PROGRAM_BUILD_TARGET
                    || matches!(*krate, "core" | "iqleb-image") && targets.iter().any(|t| t == name)
                {
                    selection.targets.insert(name.to_string());
                } else {
                    selection.modules.insert(format!("{name}::"));
                }
            }
            _ => {
                if let Some(src) = parts.iter().position(|part| *part == "src") {
                    let module = parts[src + 1..].join("::");
                    let module = module.trim_end_matches(".rs");
                    let module = module.trim_end_matches("::mod");
                    if module.split("::").any(|part| part == "tests") {
                        selection.units.insert(format!("{module}::"));
                    }
                }
            }
        }
    }
    let read_fallback = paths.iter().any(|path| {
        path.starts_with(READ_PREFIX)
            && !READER_TARGETS
                .iter()
                .any(|reader| path.starts_with(reader.prefix))
    });
    for source in SOURCE_TARGETS {
        let skipped = source.prefix == READ_PREFIX && !read_fallback;
        if !skipped && paths.iter().any(|path| path.starts_with(source.prefix)) {
            let known = source
                .targets
                .iter()
                .filter(|name| core_targets.iter().any(|t| t == *name));
            selection.targets.extend(known.map(|name| name.to_string()));
            selection
                .modules
                .extend(source.filters.iter().map(|filter| filter.to_string()));
        }
    }
    let mut readers = READER_TARGETS
        .iter()
        .filter(|reader| paths.iter().any(|path| path.starts_with(reader.prefix)))
        .peekable();
    if readers.peek().is_some() {
        let floor = FLOOR_TARGETS.iter().copied();
        let named = readers
            .by_ref()
            .fold(floor.collect::<Vec<_>>(), |mut all, reader| {
                all.extend(reader.targets);
                selection
                    .modules
                    .extend(reader.filters.iter().map(|filter| filter.to_string()));
                all
            });
        let known = named
            .iter()
            .filter(|name| core_targets.iter().any(|t| t == *name));
        selection.targets.extend(known.map(|name| name.to_string()));
        selection
            .modules
            .extend(FLOOR_FILTERS.iter().map(|filter| filter.to_string()));
    }
    selection
}

pub(super) fn widen_helper_folders(selection: &mut Selection, paths: &[String], dir: &Path) {
    for path in paths {
        let [krate, "tests", folder, _, ..] = path.split('/').collect::<Vec<_>>()[..] else {
            continue;
        };
        let tests = dir.join(krate).join("tests");
        let helpers_only = tests.join(folder).is_dir()
            && !tests.join(format!("{folder}.rs")).exists()
            && !has_tests(&tests.join(folder));
        if helpers_only && selection.modules.remove(&format!("{folder}::")) {
            selection.crates.insert(krate.to_string());
        }
    }
}

fn has_tests(folder: &Path) -> bool {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let path = entry.path();
            if path.is_dir() {
                return has_tests(&path);
            }
            path.extension().is_some_and(|kind| kind == "rs")
                && std::fs::read_to_string(&path)
                    .is_ok_and(|text| text.contains("#[test]") || text.contains("proptest!"))
        })
}

pub(super) fn expand_crates(selection: &mut Selection, dir: &Path) {
    for krate in std::mem::take(&mut selection.crates) {
        let root = dir.join(&krate);
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
        selection.targets.extend(
            test_targets(&manifest)
                .into_iter()
                .filter(|name| !name.starts_with("integration")),
        );
        let registries = std::fs::read_dir(root.join("tests"))
            .into_iter()
            .flatten()
            .flatten();
        for registry in registries {
            let name = registry.file_name().to_string_lossy().into_owned();
            if FILE_TARGET_CRATES.contains(&krate.as_str()) {
                if let Some(stem) = name.strip_suffix(".rs") {
                    selection.targets.insert(stem.to_string());
                }
            } else if name.starts_with("integration") && name.ends_with(".rs") {
                let text = std::fs::read_to_string(registry.path()).unwrap_or_default();
                selection.modules.extend(
                    text.lines()
                        .filter_map(|line| line.strip_prefix("mod ")?.strip_suffix(';'))
                        .map(|name| format!("{name}::")),
                );
            }
        }
    }
}

pub(super) fn empty_note(paths: &[String]) -> &'static str {
    if paths
        .iter()
        .any(|path| path.starts_with("core/src/") && path.ends_with(".rs"))
    {
        "tests: 0 selected (source change under core/src/ without a mapped target)"
    } else {
        "tests: 0 selected"
    }
}

pub(super) fn test_targets(manifest: &str) -> Vec<String> {
    let mut in_test = false;
    let mut names = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_test = line == "[[test]]";
        } else if let Some(name) = line.strip_prefix("name = ").filter(|_| in_test) {
            names.push(name.trim_matches('"').to_string());
        }
    }
    names
}
