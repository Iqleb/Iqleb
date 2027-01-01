use super::*;
use iqleb_formats::{allowed_outputs, INPUT_EXTENSIONS};
use windows::core::HSTRING;
use windows::Win32::UI::Shell::{
    SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHGetIDListFromObject,
};

fn shell_selection(paths: &[PathBuf]) -> IShellItemArray {
    let mut pidls = Vec::new();
    for path in paths {
        let wide = HSTRING::from(path.as_os_str());
        let item: IShellItem =
            unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.unwrap();
        pidls.push(
            unsafe { SHGetIDListFromObject(&item) }
                .unwrap()
                .cast_const(),
        );
    }
    let selection = unsafe { SHCreateShellItemArrayFromIDLists(&pidls) }.unwrap();
    for pidl in pidls {
        unsafe { CoTaskMemFree(Some(pidl.cast())) };
    }
    selection
}

#[test]
fn a_folder_named_like_a_data_file_is_not_a_conversion_input() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let dir = std::env::temp_dir().join(format!("iqleb-shell-folder-{}", std::process::id()));
    let folder = dir.join("spark.csv");
    std::fs::create_dir_all(&folder).unwrap();
    let file = dir.join("data.csv");
    std::fs::write(&file, b"a\n1\n").unwrap();
    assert_eq!(
        selection_inputs(Some(&shell_selection(std::slice::from_ref(&file)))),
        Some(vec![InputFormat::Csv])
    );
    assert_eq!(
        selection_inputs(Some(&shell_selection(std::slice::from_ref(&folder)))),
        None
    );
    assert_eq!(
        selection_inputs(Some(&shell_selection(&[file, folder]))),
        None
    );
    std::fs::remove_dir_all(dir).unwrap();
    unsafe { CoUninitialize() };
}

const TEST_PROGRAM: &str = r"C:\Program Files\WindowsApps\iqleb\iqleb-app.exe";

#[test]
fn compressed_selection_matches_core_admission_and_preserves_paths() {
    use iqleb_formats::COMPRESSION_EXTENSIONS;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let dir = std::env::temp_dir().join(format!("iqleb-shell-compressed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let dir = Path::new(dir.to_str().unwrap().trim_start_matches(r"\\?\"));
    let make_selection = |names: &[String]| {
        let paths: Vec<_> = names.iter().map(|name| dir.join(name)).collect();
        for path in &paths {
            std::fs::write(path, b"").unwrap();
        }
        (shell_selection(&paths), paths)
    };
    for ext in INPUT_EXTENSIONS {
        for wrapper in COMPRESSION_EXTENSIONS {
            for name in [
                format!("data.{ext}.{wrapper}"),
                format!("DATA.{ext}.{wrapper}").to_uppercase(),
            ] {
                let (selection, paths) = make_selection(&[name]);
                let expected = InputFormat::from_path(&paths[0])
                    .ok()
                    .map(|input| vec![input]);
                assert_eq!(
                    selection_inputs(Some(&selection)),
                    expected,
                    "{}",
                    paths[0].display()
                );
            }
        }
    }
    for names in [
        vec!["first.csv.gz", "second.jsonl.zstd", "third.tsv"],
        vec!["first.csv.gz", "second.png"],
        vec!["first.csv.gz", "second.parquet.gz"],
        vec!["first.csv.gz", "archive.zip"],
        vec!["bare.gz"],
        vec!["nested.csv.gz.xz"],
    ] {
        let names: Vec<_> = names.into_iter().map(str::to_string).collect();
        let (selection, paths) = make_selection(&names);
        let expected: Option<Vec<_>> = paths
            .iter()
            .map(|path| InputFormat::from_path(path).ok())
            .collect();
        let inputs = selection_inputs(Some(&selection));
        assert_eq!(inputs, expected);
        if names.len() == 3 {
            let inputs = inputs.unwrap();
            assert!(has_common_target(&inputs));
            for to in OutputFormat::ALL {
                assert_eq!(
                    every_input_allows(&inputs, to),
                    inputs
                        .iter()
                        .all(|&input| allowed_outputs(input).contains(&to))
                );
            }
            assert_eq!(selection_paths(&selection), paths);
            assert_eq!(
                chunk_argv_groups(Path::new(TEST_PROGRAM), &paths, OutputFormat::Parquet),
                vec![vec![
                    OsString::from("convert-silent"),
                    paths[0].clone().into_os_string(),
                    paths[1].clone().into_os_string(),
                    paths[2].clone().into_os_string(),
                    OsString::from("--to"),
                    OsString::from("parquet"),
                ]]
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    unsafe { CoUninitialize() };
}

#[test]
fn clsid_constant_matches_identity_string() {
    assert_eq!(
        format!("{:?}", CLSID_CONVERT_COMMAND).to_ascii_uppercase(),
        identity::CLSID_IQLEB_CONVERT_COMMAND.to_ascii_uppercase()
    );
}

#[test]
fn dll_reports_unloadable_only_when_no_objects_are_live() {
    assert_eq!(DllCanUnloadNow(), S_OK);
    let command = ConvertCommand::new();
    assert_eq!(DllCanUnloadNow(), S_FALSE);
    drop(command);
    assert_eq!(DllCanUnloadNow(), S_OK);
}

#[test]
fn arg_units_counts_non_bmp_surrogate_pairs_as_two_units() {
    assert_eq!(arg_units(OsStr::new("\u{1F600}")), 3);
    assert_eq!(arg_units(OsStr::new("a\u{1F600}b")), 5);
    assert_eq!(arg_units(OsStr::new("plain.csv")), 10);
}

#[test]
fn chunking_small_batches_is_byte_identical_to_convert_args() {
    let paths = vec![
        PathBuf::from(r"C:\data\a.csv"),
        PathBuf::from(r"C:\data\b.csv"),
        PathBuf::from(r"C:\data\c.csv"),
    ];
    assert_eq!(
        chunk_argv_groups(Path::new(TEST_PROGRAM), &paths, OutputFormat::Parquet),
        vec![convert_args(&paths, OutputFormat::Parquet)]
    );
    let one = vec![PathBuf::from("input.csv")];
    assert_eq!(
        chunk_argv_groups(Path::new(TEST_PROGRAM), &one, OutputFormat::Json),
        vec![convert_args(&one, OutputFormat::Json)]
    );
}

#[test]
fn chunking_splits_a_huge_batch_into_groups_within_the_bound() {
    let paths: Vec<PathBuf> = (0..300)
        .map(|i| PathBuf::from(format!(r"C:\long\dir\file{i:03}") + &"x".repeat(500)))
        .collect();
    let groups = chunk_argv_groups(Path::new(TEST_PROGRAM), &paths, OutputFormat::Parquet);
    assert!(groups.len() > 1);
    for group in &groups {
        let units: usize = group.iter().map(|t| arg_units(t)).sum();
        assert!(
            units <= MAX_COMMAND_LINE_UNITS,
            "group argv of {units} units exceeds the {MAX_COMMAND_LINE_UNITS}-unit bound"
        );
    }
}

#[test]
fn chunking_never_drops_or_duplicates_a_path_across_groups() {
    let paths: Vec<PathBuf> = (0..400)
        .map(|i| PathBuf::from(format!("C:\\data\\{i}.csv") + &"x".repeat(150)))
        .collect();
    let groups = chunk_argv_groups(Path::new(TEST_PROGRAM), &paths, OutputFormat::Json);
    assert!(groups.len() > 1);
    let flattened: Vec<PathBuf> = groups
        .iter()
        .flat_map(|group| group[1..group.len() - 2].iter().map(PathBuf::from))
        .collect();
    assert_eq!(flattened, paths);
}

#[test]
fn chunking_keeps_a_path_too_long_for_its_own_group() {
    let long = PathBuf::from(format!("C:\\{}", "y".repeat(31_000)));
    assert!(arg_units(long.as_os_str()) > MAX_COMMAND_LINE_UNITS);
    let groups = chunk_argv_groups(
        Path::new(TEST_PROGRAM),
        std::slice::from_ref(&long),
        OutputFormat::Parquet,
    );
    assert_eq!(
        groups,
        vec![vec![
            OsString::from("convert-silent"),
            long.into_os_string(),
            OsString::from("--to"),
            OsString::from("parquet"),
        ]]
    );
}

#[test]
fn chunking_empty_selection_produces_no_group() {
    assert!(chunk_argv_groups(Path::new(TEST_PROGRAM), &[], OutputFormat::Parquet).is_empty());
}

#[test]
fn every_group_of_a_large_selection_under_a_path_with_spaces_spawns() {
    let program = Path::new(r"C:\Windows\System32\hostname.exe");
    let paths: Vec<PathBuf> = (1..=1800)
        .map(|i| PathBuf::from(format!(r"X:\My Files\{i}.csv")))
        .collect();
    let groups = chunk_argv_groups(program, &paths, OutputFormat::Parquet);
    for group in &groups {
        let mut child = std::process::Command::new(program)
            .args(group)
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .expect("a chunked group must fit the command line");
        child.wait().unwrap();
    }
}

#[test]
fn arg_units_counts_the_quotes_around_an_argument_with_a_space() {
    assert_eq!(arg_units(OsStr::new("a b.csv")), 10);
    assert_eq!(arg_units(OsStr::new("a\tb")), 6);
}

#[test]
fn open_in_excel_is_the_first_action_and_every_format_follows_in_order() {
    let actions: Vec<Action> = (0..).map_while(Action::at).collect();
    assert_eq!(actions.len(), ACTION_COUNT);
    assert_eq!(actions[0], Action::OpenInExcel);
    for (action, to) in actions[1..].iter().zip(OutputFormat::ALL) {
        assert_eq!(*action, Action::Convert(to));
    }
}

#[test]
fn open_in_excel_starts_the_app_with_its_verb_and_the_file() {
    let path = PathBuf::from(r"C:\my data\a.parquet");
    assert_eq!(
        Action::OpenInExcel.argv_groups(Path::new(TEST_PROGRAM), std::slice::from_ref(&path)),
        [[OsString::from("open-in-excel"), path.into_os_string()]]
    );
}

#[test]
fn a_ts_without_a_path_is_never_taken_for_a_stream() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let this_pc = shell_selection(&["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into()]);
    assert_eq!(
        ambiguous_files(Some(&this_pc), &[InputFormat::Mpegts]),
        [PathBuf::new()]
    );
    drop(this_pc);
    unsafe { CoUninitialize() };
}
