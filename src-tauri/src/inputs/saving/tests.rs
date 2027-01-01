use std::sync::{Arc, Barrier};

use iqleb_core::{ConversionCancellation, ConvertOptions};

use super::*;
use crate::test_support::{allow_writing, file_names, link_folder};

const OLD: &str = "the older file";

fn known(folders: &[&Path]) -> KnownFolders {
    let known = KnownFolders::default();
    for folder in folders {
        known.record(folder);
    }
    known
}

fn args(folder: &Path, rule: ExistingRule) -> SavingArgs {
    SavingArgs {
        folder: Some(folder.display().to_string()),
        on_existing: Some(rule),
        keep: None,
    }
}

fn saving(folder: Option<&Path>, replace: bool) -> Saving {
    Saving {
        folder: folder.map(Path::to_path_buf),
        replace,
        keep: Vec::new(),
    }
}

fn csv(dir: &Path, name: &str) -> PathBuf {
    let input = dir.join(name);
    std::fs::write(&input, "value\n777\n").unwrap();
    input
}

fn convert(input: &Path, reserved: &ReservedOutput, to: OutputFormat) -> Result<(), AppError> {
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    crate::publish::convert_proved(
        input,
        reserved,
        &options,
        &ConversionCancellation::new(),
        |_| {},
        || {},
    )
    .map(|_| ())
}

fn refusal(args: SavingArgs, known: &KnownFolders) -> String {
    args.checked(known).expect_err("refused").kind
}

#[test]
fn a_chosen_folder_receives_the_output_under_the_input_name() {
    let from = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    let input = csv(from.path(), "data.csv");
    let saving = args(into.path(), ExistingRule::Number)
        .checked(&known(&[into.path()]))
        .unwrap();

    let reserved = saving.single(&input, OutputFormat::Json).unwrap();
    assert_eq!(reserved.path(), into.path().join("data.json"));
    convert(&input, &reserved, OutputFormat::Json).unwrap();
    drop(reserved);

    assert_eq!(file_names(into.path()), ["data.json"]);
    assert_eq!(file_names(from.path()), ["data.csv"]);
}

#[test]
fn no_folder_keeps_the_output_next_to_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let saving = SavingArgs::default().checked(&known(&[])).unwrap();
    let reserved = saving.single(&input, OutputFormat::Json).unwrap();
    assert_eq!(reserved.path(), dir.path().join("data.json"));
    assert!(!reserved.replaces());
}

#[test]
fn a_folder_the_user_never_chose_is_forbidden() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        refusal(args(dir.path(), ExistingRule::Number), &known(&[])),
        "forbidden"
    );
    assert_eq!(
        refusal(
            args(Path::new("relative"), ExistingRule::Number),
            &known(&[])
        ),
        "forbidden"
    );
}

#[test]
fn a_missing_folder_is_refused_before_any_output() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone");
    assert_eq!(
        refusal(args(&gone, ExistingRule::Number), &known(&[&gone])),
        "output-folder-missing"
    );
    assert!(file_names(dir.path()).is_empty());
}

#[test]
fn a_file_given_as_the_folder_is_refused_before_any_output() {
    let dir = tempfile::tempdir().unwrap();
    let file = csv(dir.path(), "notes.csv");
    assert_eq!(
        refusal(args(&file, ExistingRule::Replace), &known(&[&file])),
        "output-folder-not-a-folder"
    );
    assert_eq!(file_names(dir.path()), ["notes.csv"]);
}

#[test]
fn a_read_only_folder_is_refused_before_any_output() {
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    allow_writing(&locked, false);
    let probe = locked.join("probe");
    if std::fs::write(&probe, b"").is_ok() {
        std::fs::remove_file(&probe).unwrap();
        allow_writing(&locked, true);
        eprintln!("skipping: this process can write to a folder that denies it, as root with DAC override can");
        return;
    }
    let kind = refusal(args(&locked, ExistingRule::Number), &known(&[&locked]));
    allow_writing(&locked, true);
    assert_eq!(kind, "output-folder-read-only");
    assert!(file_names(&locked).is_empty());
}

#[test]
fn checking_a_writable_folder_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    args(dir.path(), ExistingRule::Number)
        .checked(&known(&[dir.path()]))
        .unwrap();
    assert!(file_names(dir.path()).is_empty());
}

#[test]
fn replace_takes_the_exact_planned_name_and_swaps_the_file_when_complete() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let old = dir.path().join("data.json");
    std::fs::write(&old, OLD).unwrap();

    let reserved = saving(None, true)
        .single(&input, OutputFormat::Json)
        .unwrap();
    assert_eq!(reserved.path(), old);
    assert!(reserved.replaces());
    assert_eq!(std::fs::read_to_string(&old).unwrap(), OLD);
    convert(&input, &reserved, OutputFormat::Json).unwrap();
    drop(reserved);

    assert!(std::fs::read_to_string(&old).unwrap().contains("777"));
    assert_eq!(file_names(dir.path()), ["data.csv", "data.json"]);
}

#[test]
fn a_request_that_names_no_rule_never_replaces() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    std::fs::write(dir.path().join("data.json"), OLD).unwrap();

    let reserved = SavingArgs::default()
        .checked(&known(&[]))
        .unwrap()
        .single(&input, OutputFormat::Json)
        .unwrap();

    assert!(!reserved.replaces());
    assert_eq!(reserved.path(), dir.path().join("data (1).json"));
}

#[test]
fn keeping_both_never_replaces_and_numbers_the_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let old = dir.path().join("data.json");
    std::fs::write(&old, OLD).unwrap();

    let reserved = saving(None, false)
        .single(&input, OutputFormat::Json)
        .unwrap();
    assert_eq!(reserved.path(), dir.path().join("data (1).json"));
    assert!(!reserved.replaces());
    convert(&input, &reserved, OutputFormat::Json).unwrap();
    assert_eq!(std::fs::read_to_string(&old).unwrap(), OLD);
}

#[test]
fn a_failed_conversion_leaves_the_older_file_intact() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("broken.json");
    std::fs::write(&input, "{").unwrap();
    let old = dir.path().join("broken.csv");
    std::fs::write(&old, OLD).unwrap();

    let reserved = saving(None, true)
        .single(&input, OutputFormat::Csv)
        .unwrap();
    assert!(reserved.replaces());
    convert(&input, &reserved, OutputFormat::Csv).expect_err("the input is not JSON");
    drop(reserved);

    assert_eq!(std::fs::read_to_string(&old).unwrap(), OLD);
    assert_eq!(file_names(dir.path()), ["broken.csv", "broken.json"]);
}

#[test]
fn replace_never_takes_the_input_itself() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let reserved = saving(None, true)
        .single(&input, OutputFormat::Csv)
        .unwrap();
    assert_eq!(reserved.path(), dir.path().join("data (1).csv"));
    assert!(!reserved.replaces());
}

#[test]
fn replace_never_takes_a_hard_link_to_the_input() {
    let from = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    let input = csv(from.path(), "data.csv");
    std::fs::hard_link(&input, into.path().join("data.json")).unwrap();

    let reserved = saving(Some(into.path()), true)
        .single(&input, OutputFormat::Json)
        .unwrap();
    assert_eq!(reserved.path(), into.path().join("data (1).json"));
    assert!(!reserved.replaces());
}

#[test]
fn replace_never_takes_another_input_of_the_same_batch() {
    let dir = tempfile::tempdir().unwrap();
    let first = csv(dir.path(), "data.json");
    let second = csv(dir.path(), "data.csv");
    let planned = saving(None, true)
        .files(vec![second, first], OutputFormat::Json)
        .unwrap();
    let reserved = planned[0].1.as_ref().unwrap();
    assert_eq!(reserved.path(), dir.path().join("data (1).json"));
    assert!(!reserved.replaces());
}

fn keeping(folder: Option<&Path>, files: &[&Path]) -> Saving {
    let args = SavingArgs {
        folder: folder.map(|folder| folder.display().to_string()),
        on_existing: Some(ExistingRule::Replace),
        keep: Some(
            files
                .iter()
                .map(|file| file.display().to_string())
                .collect(),
        ),
    };
    args.planned(&known(folder.as_slice())).unwrap()
}

#[test]
fn replace_never_takes_a_file_the_command_is_told_to_keep() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let skipped = dir.path().join("data.json");
    std::fs::write(&skipped, OLD).unwrap();
    let saving = keeping(None, &[&skipped]);

    let planned = saving
        .plan_files(vec![input.display().to_string()], OutputFormat::Json)
        .unwrap();
    let mut targets = saving
        .targets(vec![(input.clone(), Ok(OutputFormat::Json))])
        .unwrap();
    let reserved = targets.remove(0).1.unwrap();
    convert(&input, &reserved, OutputFormat::Json).unwrap();

    assert!(planned[0].renamed && !planned[0].replaces);
    assert_eq!(reserved.path(), dir.path().join("data (1).json"));
    assert_eq!(std::fs::read_to_string(&skipped).unwrap(), OLD);
}

#[test]
fn a_mirrored_replace_never_takes_a_file_the_command_is_told_to_keep() {
    let dir = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let kept = into.path().join("data.json");
    std::fs::write(&kept, OLD).unwrap();
    let saving = keeping(Some(into.path()), &[&kept]);

    let (targets, _created) = saving
        .kept_targets(vec![(input, Ok(OutputFormat::Json))], Some(dir.path()))
        .unwrap();

    let reserved = targets[0].1.as_ref().unwrap();
    assert_eq!(reserved.path(), into.path().join("data (1).json"));
    assert!(!reserved.replaces());
}

#[test]
fn a_combined_pdf_never_replaces_a_file_the_command_is_told_to_keep() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("a-combined.pdf");
    std::fs::write(&kept, OLD).unwrap();

    let reserved = keeping(None, &[&kept])
        .combined(&[dir.path().join("a.png"), dir.path().join("b.png")])
        .unwrap();

    assert_eq!(reserved.path(), dir.path().join("a-combined (1).pdf"));
    assert!(!reserved.replaces());
}

#[test]
#[cfg(windows)]
fn replace_never_takes_a_case_variant_of_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "DATA.CSV");
    let reserved = saving(None, true)
        .single(&input, OutputFormat::Csv)
        .unwrap();
    assert_eq!(reserved.path(), dir.path().join("DATA (1).csv"));
    assert!(!reserved.replaces());
    assert_eq!(file_names(dir.path()).len(), 2);
}

#[test]
fn replace_never_takes_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    std::fs::create_dir(dir.path().join("data.json")).unwrap();
    let reserved = saving(None, true)
        .single(&input, OutputFormat::Json)
        .unwrap();
    assert_eq!(reserved.path(), dir.path().join("data (1).json"));
    assert!(!reserved.replaces());
}

#[test]
fn replace_never_takes_a_numbered_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    std::fs::create_dir(dir.path().join("data.json")).unwrap();
    std::fs::write(dir.path().join("data (1).json"), OLD).unwrap();
    let reserved = saving(None, true)
        .single(&input, OutputFormat::Json)
        .unwrap();
    assert_eq!(reserved.path(), dir.path().join("data (2).json"));
    assert!(!reserved.replaces());
}

#[test]
fn two_replacing_conversions_never_share_one_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    std::fs::write(dir.path().join("data.json"), OLD).unwrap();
    let replacing = saving(None, true);
    let first = replacing.single(&input, OutputFormat::Json).unwrap();
    let second = replacing.single(&input, OutputFormat::Json).unwrap();
    assert!(first.replaces());
    assert_eq!(second.path(), dir.path().join("data (1).json"));
    assert!(!second.replaces());
}

#[test]
fn conversions_racing_for_one_name_all_keep_their_own_file() {
    const RACERS: usize = 8;
    let from = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    let input = csv(from.path(), "data.csv");
    let start = Arc::new(Barrier::new(RACERS));
    let racers: Vec<_> = (0..RACERS)
        .map(|_| {
            let (input, folder, start) = (input.clone(), into.path().to_path_buf(), start.clone());
            std::thread::spawn(move || {
                start.wait();
                let reserved = saving(Some(&folder), false)
                    .single(&input, OutputFormat::Json)
                    .unwrap();
                convert(&input, &reserved, OutputFormat::Json).unwrap();
                reserved.path().to_path_buf()
            })
        })
        .collect();
    let written: HashSet<PathBuf> = racers
        .into_iter()
        .map(|racer| racer.join().unwrap())
        .collect();

    assert_eq!(written.len(), RACERS);
    assert_eq!(file_names(into.path()).len(), RACERS);
    for output in written {
        assert!(std::fs::read_to_string(output).unwrap().contains("777"));
    }
}

fn reserved_as_planned(reserved: &[&ReservedOutput], bases: &[&str]) -> Vec<(String, bool, bool)> {
    reserved
        .iter()
        .zip(bases)
        .map(|(output, base)| {
            (
                output.path().display().to_string(),
                output.replaces(),
                output.path().file_name().unwrap().to_string_lossy() != *base,
            )
        })
        .collect()
}

fn as_tuples(planned: Vec<PlannedOutput>) -> Vec<(String, bool, bool)> {
    planned
        .into_iter()
        .map(|output| (output.path, output.replaces, output.renamed))
        .collect()
}

#[test]
fn the_plan_names_what_a_single_conversion_reserves() {
    for replace in [false, true] {
        let from = tempfile::tempdir().unwrap();
        let into = tempfile::tempdir().unwrap();
        let input = csv(from.path(), "data.csv");
        std::fs::write(into.path().join("data.json"), OLD).unwrap();
        let saving = saving(Some(into.path()), replace);
        let before = file_names(into.path());

        let planned = saving
            .plan_files(vec![input.display().to_string()], OutputFormat::Json)
            .unwrap();
        assert_eq!(file_names(into.path()), before, "planning writes nothing");
        let reserved = saving.single(&input, OutputFormat::Json).unwrap();

        let planned = as_tuples(planned);
        assert_eq!(planned, reserved_as_planned(&[&reserved], &["data.json"]));
        assert_eq!((planned[0].1, planned[0].2), (replace, !replace));
    }
}

#[test]
fn the_plan_names_what_a_batch_reserves() {
    for replace in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let inputs = vec![
            csv(dir.path(), "data.csv"),
            csv(dir.path(), "data.tsv"),
            csv(dir.path(), "other.csv"),
        ];
        std::fs::write(dir.path().join("data.json"), OLD).unwrap();
        let saving = saving(None, replace);
        let before = file_names(dir.path());

        let planned = saving
            .plan_files(
                inputs.iter().map(|i| i.display().to_string()).collect(),
                OutputFormat::Json,
            )
            .unwrap();
        assert_eq!(file_names(dir.path()), before, "planning writes nothing");
        let reserved = saving.files(inputs, OutputFormat::Json).unwrap();
        let reserved: Vec<&ReservedOutput> = reserved
            .iter()
            .map(|(_, output)| output.as_ref().unwrap())
            .collect();

        assert_eq!(
            as_tuples(planned),
            reserved_as_planned(&reserved, &["data.json", "data.json", "other.json"])
        );
        assert_ne!(reserved[0].path(), reserved[1].path());
    }
}

#[test]
fn the_plan_names_what_a_fan_out_reserves() {
    let fan_outs = [
        ("book.xlsx", ["North", "South"], OutputFormat::Csv),
        ("moving.gif", ["1", "2"], OutputFormat::Png),
        ("deck.pptx", ["001", "002"], OutputFormat::Png),
        ("faces.ttc", ["001", "002"], OutputFormat::Ttf),
    ];
    for (replace, (name, labels, to)) in [false, true]
        .into_iter()
        .flat_map(|replace| fan_outs.map(|fan_out| (replace, fan_out)))
    {
        let from = tempfile::tempdir().unwrap();
        let into = tempfile::tempdir().unwrap();
        let input = csv(from.path(), name);
        let labels = labels.map(str::to_owned);
        let bases: Vec<String> = labels
            .iter()
            .map(|label| {
                iqleb_core::sheet_output_path(&input, label, to)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        std::fs::write(into.path().join(&bases[1]), OLD).unwrap();
        let saving = saving(Some(into.path()), replace);
        let before = file_names(into.path());

        let planned = saving.plan_sheets(&input, &labels, to).unwrap();
        assert_eq!(file_names(into.path()), before, "planning writes nothing");
        let reserved = saving.fanout(&input, &labels, to).unwrap();
        let reserved: Vec<&ReservedOutput> = reserved
            .iter()
            .map(|(_, _, output)| output.as_ref().unwrap())
            .collect();

        let planned = as_tuples(planned);
        assert_eq!(
            planned,
            reserved_as_planned(&reserved, &[&bases[0], &bases[1]])
        );
        assert_eq!((planned[1].1, planned[1].2), (replace, !replace));
    }
}

#[test]
fn the_plan_names_what_a_combined_pdf_reserves() {
    for replace in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let inputs = vec![csv(dir.path(), "scan.png"), csv(dir.path(), "next.png")];
        std::fs::write(dir.path().join("scan-combined.pdf"), OLD).unwrap();
        let saving = saving(None, replace);

        let planned = saving.plan_combined(&inputs).unwrap();
        let reserved = saving.combined(&inputs).unwrap();

        assert_eq!(
            as_tuples(planned),
            reserved_as_planned(&[&reserved], &["scan-combined.pdf"])
        );
        assert_eq!(reserved.replaces(), replace);
    }
}

#[test]
fn the_plan_skips_a_name_another_conversion_holds() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let saving = saving(None, false);
    let held = saving.single(&input, OutputFormat::Json).unwrap();
    let planned = saving
        .plan_files(vec![input.display().to_string()], OutputFormat::Json)
        .unwrap();
    assert_eq!(
        planned[0].path,
        dir.path().join("data (1).json").display().to_string()
    );
    assert!(planned[0].renamed);
    drop(held);
}

fn model(dir: &Path) -> PathBuf {
    let input = dir.join("shape.stl");
    let facet = "facet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\n";
    std::fs::write(&input, format!("solid shape\n{facet}endsolid shape\n")).unwrap();
    input
}

#[test]
fn replace_never_takes_a_model_whose_material_library_exists() {
    let from = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    let input = model(from.path());
    std::fs::write(into.path().join("shape.obj"), OLD).unwrap();
    std::fs::write(into.path().join("shape.mtl"), OLD).unwrap();
    let saving = saving(Some(into.path()), true);

    let planned = saving
        .plan_files(vec![input.display().to_string()], OutputFormat::Obj)
        .unwrap();
    assert!(!planned[0].replaces && planned[0].renamed);
    let reserved = saving.single(&input, OutputFormat::Obj).unwrap();
    assert_eq!(reserved.path(), into.path().join("shape (1).obj"));
    assert!(!reserved.replaces());
    convert(&input, &reserved, OutputFormat::Obj).unwrap();
    drop(reserved);

    for kept in ["shape.obj", "shape.mtl"] {
        assert_eq!(
            std::fs::read_to_string(into.path().join(kept)).unwrap(),
            OLD
        );
    }
    assert!(into.path().join("shape (1).obj").is_file());
}

#[test]
fn replace_takes_a_model_that_has_no_material_library() {
    let from = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    let input = model(from.path());
    let old = into.path().join("shape.obj");
    std::fs::write(&old, OLD).unwrap();

    let reserved = saving(Some(into.path()), true)
        .single(&input, OutputFormat::Obj)
        .unwrap();
    assert!(reserved.replaces());
    convert(&input, &reserved, OutputFormat::Obj).unwrap();
    drop(reserved);

    assert_ne!(std::fs::read_to_string(&old).unwrap(), OLD);
    assert!(!into.path().join("shape (1).obj").exists());
}

#[test]
#[cfg(unix)]
fn replace_never_takes_a_link_or_the_file_it_points_at() {
    let from = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    let input = csv(from.path(), "data.csv");
    let precious = from.path().join("precious.txt");
    std::fs::write(&precious, OLD).unwrap();
    let link = into.path().join("data.json");
    std::os::unix::fs::symlink(&precious, &link).unwrap();

    let reserved = saving(Some(into.path()), true)
        .single(&input, OutputFormat::Json)
        .unwrap();
    assert_eq!(reserved.path(), into.path().join("data (1).json"));
    assert!(!reserved.replaces());
    convert(&input, &reserved, OutputFormat::Json).unwrap();
    drop(reserved);

    assert_eq!(std::fs::read_to_string(&precious).unwrap(), OLD);
    assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
}

#[test]
fn replace_never_takes_the_input_reached_through_a_linked_folder() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    std::fs::create_dir(&real).unwrap();
    csv(&real, "data.csv");
    let via = dir.path().join("via");
    link_folder(&via, &real);

    let reserved = saving(Some(&real), true)
        .single(&via.join("data.csv"), OutputFormat::Csv)
        .unwrap();
    assert_eq!(reserved.path(), real.join("data (1).csv"));
    assert!(!reserved.replaces());
    drop(reserved);
    std::fs::remove_dir(&via)
        .or_else(|_| std::fs::remove_file(&via))
        .unwrap();
}

#[test]
#[cfg(windows)]
fn a_read_only_older_file_refuses_the_replacement_and_stays() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path(), "data.csv");
    let old = dir.path().join("data.json");
    std::fs::write(&old, OLD).unwrap();
    let read_only = |locked: bool| {
        let mut permissions = std::fs::metadata(&old).unwrap().permissions();
        permissions.set_readonly(locked);
        std::fs::set_permissions(&old, permissions).unwrap();
    };
    read_only(true);

    let reserved = saving(None, true)
        .single(&input, OutputFormat::Json)
        .unwrap();
    assert!(reserved.replaces());
    let error = convert(&input, &reserved, OutputFormat::Json).expect_err("the old file is locked");
    drop(reserved);
    read_only(false);

    assert_eq!(error.fields["detailTag"], "output-replace-refused");
    assert_eq!(std::fs::read_to_string(&old).unwrap(), OLD);
    assert_eq!(file_names(dir.path()), ["data.csv", "data.json"]);
}

#[test]
fn exactly_the_fanout_cap_of_targets_is_planned() {
    let items = (0..MAX_FANOUT_FILES)
        .map(|i| {
            (
                PathBuf::from(format!("f{i}.csv")),
                Err(crate::error::internal_error("refused")),
            )
        })
        .collect();
    let planned = Saving::default().targets(items).unwrap();
    assert_eq!(planned.len(), MAX_FANOUT_FILES);
}
