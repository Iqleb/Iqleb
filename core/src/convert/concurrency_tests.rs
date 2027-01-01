use super::text_parquet_jobs;

#[test]
fn text_reader_and_parquet_writer_share_available_cores() {
    assert_eq!(text_parquet_jobs(1), (1, 1));
    assert_eq!(text_parquet_jobs(2), (1, 1));
    assert_eq!(text_parquet_jobs(4), (2, 2));
    assert_eq!(text_parquet_jobs(8), (4, 4));
    assert_eq!(text_parquet_jobs(16), (12, 4));
}
