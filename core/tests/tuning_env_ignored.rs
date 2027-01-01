use iqleb_core::{convert, process_resources, ConvertOptions, OutputFormat};

#[test]
fn the_engine_ignores_invalid_tuning_values_that_the_cli_refuses() {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "300MB");
    std::env::set_var("IQLEB_CPU_BUDGET", "-2");
    std::env::set_var("IQLEB_PARQUET_JOBS", "many");
    std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "many");
    assert!(iqleb_core::invalid_tuning_environment().is_some());

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    std::fs::write(&input, "a,b\n1,2\n").unwrap();
    let output = dir.path().join("data.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).expect("invalid values are ignored");
    assert!(output.exists());

    let (cpu, memory) = process_resources().limits();
    assert_eq!(cpu, std::thread::available_parallelism().unwrap().get());
    assert_ne!(memory, 300 * 1024 * 1024);
}
