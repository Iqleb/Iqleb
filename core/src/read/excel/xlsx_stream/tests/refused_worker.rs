use super::support::*;
use super::*;
use crate::worker_fallback::REFUSE_WORKERS;

fn batches(path: &Path, refused: bool) -> (Option<u64>, Vec<RecordBatch>) {
    REFUSE_WORKERS.set(refused);
    let source = open(path, None, &ConversionCancellation::new());
    REFUSE_WORKERS.set(false);
    let source = source.unwrap().unwrap();
    (
        source.total_rows,
        source.batches.map(Result::unwrap).collect(),
    )
}

#[test]
fn a_refused_worker_reads_the_same_batches_on_the_calling_thread() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = String::from(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>n</t></is></c><c r="B1" t="inlineStr"><is><t>s</t></is></c></row>"#,
    );
    for row in 2..=20_000 {
        rows.push_str(&format!(
            r#"<row r="{row}"><c r="A{row}"><v>{row}.25</v></c><c r="B{row}" t="inlineStr"><is><t>row {row}</t></is></c></row>"#
        ));
    }
    let path = write_xlsx_with(dir.path(), &sheet(&rows), &[]);
    let threaded = batches(&path, false);
    let inline = batches(&path, true);
    assert!(threaded.1.len() > 1);
    assert_eq!(inline, threaded);
}
