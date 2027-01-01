use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;

use super::*;

const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png");
const ORDERS: &str = "id,city\n1,Homs\n2,Aleppo\n";

fn to(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        ..ConvertOptions::default()
    }
}

fn orders(dir: &Path) -> PathBuf {
    let input = dir.join("orders.csv");
    std::fs::write(&input, ORDERS).unwrap();
    input
}

fn picture(dir: &Path) -> PathBuf {
    let input = dir.join("logo.png");
    std::fs::copy(IMAGE, &input).unwrap();
    input
}

fn convert(input: &Path, output: &Path, target: OutputFormat) -> Result<Published, AppError> {
    convert_proved(
        input,
        output,
        &to(target),
        &ConversionCancellation::new(),
        |_| {},
        || {},
    )
}

#[test]
fn a_table_route_reports_matching_counts_and_a_real_duration() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("orders.parquet");

    let published = convert(&orders(dir.path()), &output, OutputFormat::Parquet).unwrap();

    assert_eq!(published.verification, Some(CheckLevel::Counts));
    assert_eq!(published.report.rows, 2);
    assert!(published.duration_ms > 0);
    assert!(output.is_file());
}

#[test]
fn the_duration_covers_the_time_the_conversion_took() {
    let dir = tempfile::tempdir().unwrap();
    let input = orders(dir.path());
    let output = dir.path().join("orders.parquet");
    let wait = std::time::Duration::from_millis(60);

    let slowly = |options: &ConvertOptions| {
        std::thread::sleep(wait);
        convert_reserved(
            &input,
            &output,
            options,
            &ConversionCancellation::new(),
            |_| {},
        )
    };
    let published = proved(&input, &output, &to(OutputFormat::Parquet), slowly, || {}).unwrap();

    assert!(published.duration_ms >= wait.as_millis() as u64);
}

#[test]
fn an_image_route_reports_the_level_the_engine_compared() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path());

    let exact = convert(&input, &dir.path().join("logo.bmp"), OutputFormat::Bmp).unwrap();
    let lossy = convert(&input, &dir.path().join("logo.jpg"), OutputFormat::Jpeg).unwrap();

    assert_eq!(exact.verification, Some(CheckLevel::SampleExact));
    assert_eq!(lossy.verification, Some(CheckLevel::Structural));
    assert!(exact.duration_ms > 0 && lossy.duration_ms > 0);
}

#[test]
fn a_route_without_a_check_reports_none_and_still_a_duration() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("logo.pdf");

    let published = convert(&picture(dir.path()), &output, OutputFormat::Pdf).unwrap();

    assert_eq!(published.verification, None);
    assert!(published.duration_ms > 0);
    assert!(output.is_file());
}

#[test]
fn a_table_with_no_rows_is_published_without_a_claim() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("empty.csv");
    std::fs::write(&input, "id,city\n").unwrap();
    let output = dir.path().join("empty.jsonl");

    let published = convert(&input, &output, OutputFormat::Jsonl).unwrap();

    assert_eq!(published.verification, None);
    assert!(output.is_file());
}

fn add_a_row(output: &Path) {
    let mut written = std::fs::read(output).unwrap();
    written.extend_from_slice(b"3\tDamascus\n");
    std::fs::write(output, written).unwrap();
}

#[test]
fn a_mismatch_found_after_publishing_keeps_the_file_and_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = orders(dir.path());
    let output = dir.path().join("orders.tsv");

    let error = convert_proved(
        &input,
        &output,
        &to(OutputFormat::Tsv),
        &ConversionCancellation::new(),
        |_| {},
        || add_a_row(&output),
    )
    .err()
    .expect("the check finds the extra row");

    assert_eq!(error.kind, "verify-mismatch");
    assert_eq!(error.fields["expectedRows"], "2");
    assert_eq!(error.fields["actualRows"], "3");
    assert_eq!(error.fields[PUBLISHED_FIELD], output.display().to_string());
    assert!(output.is_file());

    let known = KnownOutputs::default();
    record_kept(&known, &error);
    assert_eq!(
        known.lookup(&output.display().to_string()),
        crate::known_outputs::OutputLookup::Known
    );
}

#[test]
fn a_mismatch_found_after_replacing_keeps_the_new_file_not_the_older_one() {
    let dir = tempfile::tempdir().unwrap();
    let input = orders(dir.path());
    let output = dir.path().join("orders.tsv");
    std::fs::write(&output, "the older file").unwrap();
    let replacing = Destination {
        path: &output,
        on_existing: iqleb_core::OnExisting::Replace,
    };

    let error = convert_proved(
        &input,
        replacing,
        &to(OutputFormat::Tsv),
        &ConversionCancellation::new(),
        |_| {},
        || add_a_row(&output),
    )
    .err()
    .expect("the check finds the extra row");

    assert_eq!(error.kind, "verify-mismatch");
    assert_eq!(error.fields[PUBLISHED_FIELD], output.display().to_string());
    let kept = std::fs::read_to_string(&output).unwrap();
    assert!(kept.contains("Homs") && !kept.contains("the older file"));
}

#[test]
fn a_route_whose_file_is_not_read_back_announces_no_check() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.csv");
    std::fs::write(&empty, "id,city\n").unwrap();

    for (input, name, target) in [
        (picture(dir.path()), "logo.bmp", OutputFormat::Bmp),
        (empty, "empty.jsonl", OutputFormat::Jsonl),
    ] {
        convert_proved(
            &input,
            &dir.path().join(name),
            &to(target),
            &ConversionCancellation::new(),
            |_| {},
            || panic!("{name} is not read back"),
        )
        .unwrap();
    }
}

#[test]
fn a_failure_before_publishing_leaves_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("broken.parquet");
    std::fs::write(&input, b"PAR1 not a parquet file").unwrap();
    let output = dir.path().join("broken.csv");

    let error = convert(&input, &output, OutputFormat::Csv)
        .err()
        .expect("a damaged input is refused");

    assert!(!error.fields.contains_key(PUBLISHED_FIELD));
    assert!(!output.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

fn pdf_with_photo(dir: &Path) -> PathBuf {
    let jpeg = dir.join("logo.jpg");
    convert(&picture(dir), &jpeg, OutputFormat::Jpeg).unwrap();
    let plain = std::fs::read(jpeg).unwrap();
    let photo = [&plain[..2], b"\xFF\xE1\0\x10Exif\0\0a camera", &plain[2..]].concat();
    let content = "q 200 0 0 200 50 500 cm /Im1 Do Q";
    let head = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
5 0 obj\n<< /Type /XObject /Subtype /Image /Width 32 /Height 32 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        content.len(),
        photo.len(),
    );
    let input = dir.join("photo.pdf");
    let tail = b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n";
    std::fs::write(&input, [head.as_bytes(), &photo, tail].concat()).unwrap();
    input
}

#[test]
fn a_pdf_becomes_a_document_with_or_without_the_camera_data_of_its_photos() {
    let dir = tempfile::tempdir().unwrap();
    let input = pdf_with_photo(dir.path());
    for (strip, first_segment) in [(true, "/9j/4A"), (false, "/9j/4Q")] {
        let document = dir.path().join(format!("photo-{strip}.docx"));
        let mut options = to(OutputFormat::Docx);
        options.image = options.image.with_strip_metadata(strip);
        convert_pdf_proved(
            &input,
            &document,
            &options,
            &ConversionCancellation::new(),
            |_| {},
        )
        .unwrap();

        let page = document.with_extension("html");
        convert(&document, &page, OutputFormat::Html).unwrap();
        let page = std::fs::read_to_string(page).unwrap();
        assert!(page.contains(&format!("base64,{first_segment}")), "{strip}");
    }
}
