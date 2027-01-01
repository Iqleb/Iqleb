use std::sync::{mpsc, Arc, Barrier};
use std::time::Duration;

use iqleb_core::{
    convert, convert_with_resources, Codec, ConvertOptions, OutputFormat, ResourceArbiter,
};

#[test]
fn scoped_callback_conversion_cannot_deadlock_its_parent() {
    if std::env::var_os("IQLEB_SCOPED_RESOURCE_CHILD").is_none() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "scoped_callback_conversion_cannot_deadlock_its_parent",
                "--nocapture",
            ])
            .env("IQLEB_SCOPED_RESOURCE_CHILD", "1")
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("scoped callback conversion deadlocked on its parent's permits");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.csv");
    std::fs::write(&input, "id\n1\n").unwrap();
    let resources = ResourceArbiter::new(1, 640 * 1024 * 1024);
    let options = ConvertOptions::default();
    convert_with_resources(
        &input,
        &dir.path().join("parent.parquet"),
        &options,
        &resources,
        |_| {
            std::thread::scope(|scope| {
                let child = scope.spawn(|| {
                    convert_with_resources(
                        &input,
                        &dir.path().join("child.parquet"),
                        &options,
                        &resources,
                        |_| {},
                    )
                });
                assert_eq!(child.join().unwrap().unwrap_err().kind(), "needs-memory");
            });
        },
    )
    .unwrap();
}

#[test]
fn document_conversions_obey_process_admission() {
    if std::env::var_os("IQLEB_DOCUMENT_RESOURCE_CHILD").is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "document_conversions_obey_process_admission",
                "--nocapture",
            ])
            .env("IQLEB_DOCUMENT_RESOURCE_CHILD", "1")
            .env("IQLEB_MEMORY_BUDGET_MB", "64")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("missing.md");
    let output = dir.path().join("untouched.docx");
    let options = |to| ConvertOptions {
        to,
        ..Default::default()
    };
    let errors = [
        iqleb_core::convert_pdf_to_docx_on_existing(
            &input,
            &output,
            iqleb_core::OnExisting::Replace,
            false,
            false,
            &iqleb_core::ConversionCancellation::new(),
            |_| {},
        )
        .unwrap_err(),
        convert(&input, &output, &options(OutputFormat::Docx), |_| {}).unwrap_err(),
        convert(&input, &output, &options(OutputFormat::PlainText), |_| {}).unwrap_err(),
    ];
    for error in errors {
        assert_eq!(error.kind(), "needs-memory");
    }
    assert!(!output.exists());
    assert_eq!(iqleb_core::process_resources().usage().memory_bytes, 0);
}

fn over_the_small_file_limit(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("over.csv");
    std::fs::write(&path, "id,name\n".to_owned() + &"1,a\n".repeat(20_000)).unwrap();
    path
}

#[test]
fn budget_and_conversion_failures_preserve_siblings_and_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    std::fs::write(&input, "id,name\n1,Amina\n2,Bob\n").unwrap();
    let over_budget = over_the_small_file_limit(dir.path());
    let missing = dir.path().join("missing.csv");
    let resources = ResourceArbiter::new(2, 128 * 1024 * 1024);
    let outputs: Vec<_> = ["budget.parquet", "missing.jsonl", "sibling.jsonl"]
        .iter()
        .map(|name| dir.path().join(name))
        .collect();
    std::fs::write(&outputs[0], b"existing destination").unwrap();
    let results = resources.map(&[0, 1, 2], 2, |&index| {
        convert_with_resources(
            [&over_budget, &missing, &input][index],
            &outputs[index],
            &ConvertOptions {
                to: if index == 0 {
                    OutputFormat::Parquet
                } else {
                    OutputFormat::Jsonl
                },
                ..Default::default()
            },
            &resources,
            |_| {},
        )
    });
    assert_eq!(results[0].as_ref().unwrap_err().kind(), "needs-memory");
    assert!(results[1].is_err());
    assert_eq!(results[2].as_ref().unwrap().rows, 2);
    assert_eq!(std::fs::read(&outputs[0]).unwrap(), b"existing destination");
    assert!(!outputs[1].exists());
    assert_eq!(
        std::fs::read(&outputs[2]).unwrap(),
        b"{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Bob\"}\n"
    );
    assert!(std::fs::read_dir(dir.path()).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".iqleb-tmp")));
    assert_eq!(
        (resources.usage().cpu_slots, resources.usage().memory_bytes),
        (0, 0)
    );
}

#[test]
fn a_tiny_csv_converts_to_parquet_under_a_256_mib_budget() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("tiny.csv");
    std::fs::write(&input, "id,name\n1,a\n2,b\n").unwrap();
    for cpu in [1, 8] {
        let resources = ResourceArbiter::new(cpu, 256 * 1024 * 1024);
        let output = dir.path().join(format!("tiny-{cpu}.parquet"));
        let report = convert_with_resources(
            &input,
            &output,
            &ConvertOptions::default(),
            &resources,
            |_| {},
        )
        .unwrap();
        assert_eq!(report.rows, 2);
        assert!(resources.usage().peak_memory_bytes <= 256 * 1024 * 1024);
        let roomy = dir.path().join(format!("roomy-{cpu}.parquet"));
        convert_with_resources(
            &input,
            &roomy,
            &ConvertOptions::default(),
            &ResourceArbiter::new(cpu, 2048 * 1024 * 1024),
            |_| {},
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&output).unwrap(),
            std::fs::read(roomy).unwrap()
        );
        let csv = dir.path().join(format!("tiny-{cpu}.csv"));
        convert_with_resources(
            &output,
            &csv,
            &ConvertOptions {
                to: OutputFormat::Csv,
                ..Default::default()
            },
            &resources,
            |_| {},
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(csv).unwrap(), "id,name\n1,a\n2,b\n");
        assert_eq!(
            (resources.usage().cpu_slots, resources.usage().memory_bytes),
            (0, 0)
        );
    }
}

#[test]
fn a_parquet_refusal_names_the_memory_it_needs_and_the_fix() {
    let dir = tempfile::tempdir().unwrap();
    let input = over_the_small_file_limit(dir.path());
    let output = dir.path().join("out.parquet");
    std::fs::write(&output, b"existing destination").unwrap();
    let resources = ResourceArbiter::new(1, 255 * 1024 * 1024);
    let error = convert_with_resources(
        &input,
        &output,
        &ConvertOptions::default(),
        &resources,
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
    assert!(
        error.to_string().ends_with(
            "conversion working set requires 256 MiB; limit is 255 MiB. Close other apps and try again, or set IQLEB_MEMORY_BUDGET_MB to 256 or more to raise the limit."
        ),
        "{error}"
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"existing destination");
    assert_eq!(resources.usage(), Default::default());
}

#[test]
fn inline_and_parallel_parquet_keep_identical_bytes_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    let expected = "id,name\n".to_owned() + &"1,Amina\n2,Bob\n".repeat(20_000);
    std::fs::write(&input, &expected).unwrap();
    let serial = ResourceArbiter::new(1, 1024 * 1024 * 1024);
    let parallel = ResourceArbiter::new(8, 2048 * 1024 * 1024);
    for codec in [
        Codec::None,
        Codec::Snappy,
        Codec::Gzip,
        Codec::Lz4,
        Codec::Zstd { level: 3 },
    ] {
        let options = ConvertOptions {
            codec,
            row_group_size: 8192,
            ..Default::default()
        };
        let inline_output = dir.path().join("inline.parquet");
        let parallel_output = dir.path().join("parallel.parquet");
        convert_with_resources(&input, &inline_output, &options, &serial, |_| {}).unwrap();
        convert_with_resources(&input, &parallel_output, &options, &parallel, |_| {}).unwrap();
        assert_eq!(
            std::fs::read(&inline_output).unwrap(),
            std::fs::read(&parallel_output).unwrap(),
            "{codec:?}"
        );
        let csv = dir.path().join("roundtrip.csv");
        convert_with_resources(
            &inline_output,
            &csv,
            &ConvertOptions {
                to: OutputFormat::Csv,
                ..Default::default()
            },
            &serial,
            |_| {},
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(csv).unwrap(), expected);
    }
}

#[test]
fn nested_conversion_callbacks_refuse_without_waiting_for_the_parent() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    std::fs::write(&input, "id,name\n1,Amina\n").unwrap();
    let resources = ResourceArbiter::new(2, 2048 * 1024 * 1024);
    let output = dir.path().join("parent.parquet");
    convert_with_resources(
        &input,
        &output,
        &ConvertOptions::default(),
        &resources,
        |_| {
            let results = resources.map(&[0, 1], 2, |&index| {
                convert_with_resources(
                    &input,
                    &dir.path().join(format!("nested-{index}.parquet")),
                    &ConvertOptions::default(),
                    &resources,
                    |_| {},
                )
                .unwrap_err()
                .kind()
            });
            assert_eq!(results, vec!["needs-memory", "needs-memory"]);
        },
    )
    .unwrap();
    assert!(output.exists());
}

#[test]
fn simultaneous_conversions_share_the_process_cpu_budget() {
    if std::env::var_os("IQLEB_RESOURCE_TEST_CHILD").is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "simultaneous_conversions_share_the_process_cpu_budget",
                "--nocapture",
            ])
            .env("IQLEB_RESOURCE_TEST_CHILD", "1")
            .env("IQLEB_CPU_BUDGET", "1")
            .env("IQLEB_MEMORY_BUDGET_MB", "2048")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    std::fs::write(&input, "id,name\n1,Amina\n2,Bob\n").unwrap();
    let first_output = dir.path().join("first.parquet");
    let second_output = dir.path().join("second.parquet");
    let (entered_tx, entered_rx) = mpsc::channel();
    let (second_tx, second_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let started = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        let first_input = input.clone();
        let first = scope.spawn(move || {
            let mut notified = false;
            convert(
                &first_input,
                &first_output,
                &ConvertOptions::default(),
                |_| {
                    if !notified {
                        notified = true;
                        entered_tx.send(()).unwrap();
                        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                    }
                },
            )
            .unwrap()
        });
        entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let started_worker = started.clone();
        let second = scope.spawn(move || {
            started_worker.wait();
            convert(&input, &second_output, &ConvertOptions::default(), |_| {
                let _ = second_tx.send(());
            })
        });
        started.wait();
        let overlapped = second_rx.recv_timeout(Duration::from_secs(1)).is_ok();
        release_tx.send(()).unwrap();
        assert_eq!(first.join().unwrap().rows, 2);
        assert_eq!(second.join().unwrap().unwrap_err().kind(), "needs-memory");
        assert!(
            !overlapped,
            "a second conversion ran while the only process CPU permit was held"
        );
    });
}
