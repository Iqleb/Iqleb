use super::*;
use crate::document_security::CancellationToken;

#[test]
fn retained_media_budget_accepts_the_limit_and_refuses_the_next_byte() {
    let mut budget = ModelBudget::default();
    budget
        .reserve_media(MAX_RETAINED_MEDIA_BYTES)
        .expect("exact media budget is permitted");
    let error = budget
        .reserve_media(1)
        .expect_err("one byte past the retained-media budget must fail");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(budget.retained_media_bytes, MAX_RETAINED_MEDIA_BYTES);
}

#[test]
fn aggregate_model_node_budget_accepts_the_limit_and_refuses_the_next_node() {
    let mut nodes = 0;
    charge_nodes(&mut nodes, MAX_MODEL_NODES).expect("exact node budget is permitted");
    let error = charge_nodes(&mut nodes, 1)
        .expect_err("one node past the aggregate model budget must fail");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(nodes, MAX_MODEL_NODES);
}

fn single_part_archive(part: &str, body: &[u8]) -> ZipArchive<File> {
    use std::io::Write;
    use zip::write::{SimpleFileOptions, ZipWriter};

    let mut file = tempfile::tempfile().expect("temp file");
    {
        let mut zip = ZipWriter::new(&mut file);
        zip.start_file(part, SimpleFileOptions::default())
            .expect("start part");
        zip.write_all(body).expect("write part");
        zip.finish().expect("finish archive");
    }
    file.seek(SeekFrom::Start(0)).expect("rewind");
    ZipArchive::new(file).expect("archive")
}

#[test]
fn read_part_reports_a_stream_limit_as_limit_exceeded() {
    let mut archive = single_part_archive("word/document.xml", &[b'a'; 4096]);
    let mut limits = ProcessingLimits::default();
    limits.package.max_entry_bytes = 8;
    let mut reads = Reads::default();
    let error = read_part(
        &mut archive,
        "word/document.xml",
        4096,
        &limits,
        &WorkControl::default(),
        &mut reads,
    )
    .expect_err("a part past the entry limit must be refused");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn read_part_reports_a_mid_read_cancel_as_cancelled() {
    let mut archive = single_part_archive("word/document.xml", &[b'a'; 4096]);
    let token = CancellationToken::new();
    let control = WorkControl::without_deadline(token.clone());
    let mut file = archive.by_name("word/document.xml").expect("part");
    let mut actual_read = 0;
    token.cancel();
    let mut reader = BoundedEntryReader::new(
        &mut file,
        "word/document.xml",
        u64::MAX,
        u64::MAX,
        &mut actual_read,
        &control,
    );
    let io_error = reader
        .read_to_end(&mut Vec::new())
        .expect_err("a cancelled read must fail");
    assert_eq!(part_read_error(io_error).code(), SafetyCode::Cancelled);
}
