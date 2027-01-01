use super::archives::*;
use super::columnar::*;
use super::documents::*;
use super::fixtures::*;
use super::sheets::*;

pub(super) enum Expect {
    Converts,
    Refuses(&'static str),
}

pub(super) struct Case {
    pub reader: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub to: &'static str,
    pub page: &'static str,
    pub budget_mb: u64,
    pub max_rss_mb: u64,
    pub max_ms: u64,
    pub says: &'static str,
    pub expect: Expect,
    pub build: fn() -> Vec<u8>,
}

const fn case(
    reader: &'static str,
    name: &'static str,
    file: &'static str,
    to: &'static str,
    expect: Expect,
    build: fn() -> Vec<u8>,
) -> Case {
    Case {
        reader,
        name,
        file,
        to,
        page: "",
        budget_mb: 256,
        max_rss_mb: 28,
        max_ms: 250,
        says: "",
        expect,
        build,
    }
}

impl Case {
    const fn budget(self, budget_mb: u64) -> Case {
        Case { budget_mb, ..self }
    }

    const fn rss(self, max_rss_mb: u64) -> Case {
        Case { max_rss_mb, ..self }
    }

    const fn millis(self, max_ms: u64) -> Case {
        Case { max_ms, ..self }
    }

    const fn page(self, page: &'static str) -> Case {
        Case { page, ..self }
    }

    const fn says(self, says: &'static str) -> Case {
        Case { says, ..self }
    }
}

const REFUSED: Expect = Expect::Refuses("document-refused/document-refused");
const MEMORY: Expect = Expect::Refuses("needs-memory/memory-requirement");
const TOO_WIDE: Expect = Expect::Refuses("needs-memory/image-too-wide");

pub(super) const CASES: &[Case] = &[
    case(
        "parquet",
        "plain-text-control",
        "t.parquet",
        "csv",
        Expect::Converts,
        parquet_plain_text,
    ),
    case(
        "parquet",
        "fixed-length-two-gib-value",
        "f.parquet",
        "csv",
        MEMORY,
        || parquet_fixed_length(i32::MAX),
    )
    .says("fixed-length column"),
    case(
        "parquet",
        "list-eight-hundred-million-elements",
        "l.parquet",
        "csv",
        MEMORY,
        || parquet_list(800_000_000),
    )
    .says("Parquet list row"),
    case(
        "parquet",
        "dictionary-offsets-past-the-budget",
        "d.parquet",
        "csv",
        MEMORY,
        || parquet_dictionary(25_165_824, 96 << 20, 5_000_000),
    )
    .says("Parquet page"),
    case(
        "avro",
        "declared-counts-without-bytes",
        "c.avro",
        "csv",
        MEMORY,
        || avro_nested_counts(1, 1500, 2000),
    )
    .says("items with no bytes"),
    case(
        "avro",
        "declared-counts-past-the-element-cap",
        "e.avro",
        "csv",
        Expect::Refuses("needs-memory/avro-refused"),
        || avro_nested_counts(100, 1, 1 << 20),
    )
    .budget(16384)
    .says("more than Iqleb reads at once")
    .millis(1500),
    case(
        "avro",
        "map-entries-with-no-value-bytes",
        "m.avro",
        "csv",
        MEMORY,
        || avro_nested_items(r#"{"type":"map","values":"null"}"#, &[0], 1, 3, 800_000),
    )
    .says("items with no bytes"),
    case(
        "avro",
        "one-byte-union-items",
        "u.avro",
        "csv",
        MEMORY,
        || {
            let union = r#"{"type":"array","items":["null","long"]}"#;
            avro_nested_items(union, &[0], 1, 3, 1_100_000)
        },
    )
    .says("items of one byte"),
    case(
        "avro",
        "fixed-items-of-size-zero",
        "z.avro",
        "csv",
        MEMORY,
        || {
            let fixed = r#"{"type":"array","items":{"type":"fixed","name":"Z","size":0}}"#;
            avro_nested_items(fixed, &[], 1, 1500, 2000)
        },
    )
    .says("items with no bytes"),
    case(
        "json",
        "bracket-depth-control",
        "d.json",
        "csv",
        Expect::Converts,
        || deep_json(10, false),
    ),
    case(
        "json",
        "bracket-depth-two-hundred-thousand",
        "d.json",
        "csv",
        Expect::Refuses("invalid-data/json-nested-too-deep"),
        || deep_json(200_000, false),
    )
    .says("recursion limit"),
    case(
        "json",
        "top-level-arrays-two-hundred-thousand",
        "a.json",
        "csv",
        Expect::Refuses("invalid-data/json-nested-too-deep"),
        || nested_arrays(200_000),
    )
    .says("recursion limit"),
    case(
        "json",
        "objects-nested-past-inference-depth",
        "n.json",
        "csv",
        Expect::Converts,
        || nested_objects(40),
    )
    .says("nests deeper than 32 levels"),
    case(
        "jsonl",
        "bracket-depth-two-hundred-thousand",
        "d.jsonl",
        "csv",
        Expect::Refuses("invalid-data/jsonl-line-not-json"),
        || deep_json(200_000, true),
    )
    .says("recursion limit"),
    case(
        "json",
        "record-past-16-mib",
        "r.json",
        "csv",
        Expect::Refuses("invalid-data/json-record-too-large"),
        || json_records(1, 16 << 20, false),
    )
    .says("larger than the 16.0 MiB safety limit")
    .rss(48),
    case(
        "jsonl",
        "line-past-16-mib",
        "r.jsonl",
        "csv",
        Expect::Refuses("invalid-data/json-record-too-large"),
        || json_records(1, 16 << 20, true),
    )
    .says("larger than the 16.0 MiB safety limit")
    .rss(48),
    case(
        "json",
        "schema-names-past-1-mib",
        "s.json",
        "csv",
        Expect::Refuses("invalid-data/json-schema-too-large"),
        || json_wide_keys(4_000, 300),
    )
    .says("grew past 1.0 MiB"),
    case(
        "json",
        "million-fields-in-one-record",
        "k.json",
        "csv",
        Expect::Refuses("invalid-data/json-too-many-fields"),
        || json_record_repeated_key(1_000_000),
    )
    .says("more than 4,096 fields")
    .rss(40),
    case(
        "json",
        "wrapper-key-repeated-after-a-million",
        "w.json",
        "csv",
        Expect::Refuses("invalid-data/json-refused"),
        || json_wrapper_repeated_key(1_000_000),
    )
    .says("duplicate key '0' in wrapper object")
    .rss(40)
    .millis(3500),
    case(
        "json",
        "nested-key-repeated-after-a-million",
        "o.json",
        "csv",
        Expect::Refuses("invalid-data/json-refused"),
        || json_nested_repeated_key(1_000_000),
    )
    .says("duplicate key 'a.0' in record")
    .rss(240)
    .millis(5500),
    case(
        "json",
        "batch-of-two-mib-records",
        "b.json",
        "csv",
        Expect::Converts,
        || json_records(64, 2 << 20, false),
    )
    .rss(90)
    .millis(1500),
    case(
        "jsonl",
        "batch-of-two-mib-lines-in-stringified-column",
        "b.jsonl",
        "csv",
        Expect::Converts,
        || jsonl_mixed_records(64, 2 << 20),
    )
    .rss(110)
    .millis(1500),
    case(
        "avro",
        "snappy-block-declares-3-5-gib",
        "s.avro",
        "csv",
        Expect::Refuses("read-failed/avro-allocation-limit"),
        || avro_snappy_declared_length(3_500_000_000),
    )
    .says("past the 64 MiB"),
    case(
        "avro",
        "oversized-value-after-4-million-records",
        "v.avro",
        "csv",
        Expect::Refuses("read-failed/avro-allocation-limit"),
        || avro_oversized_value_after(4_194_304, 100 << 20),
    )
    .says("100.0 MiB")
    .rss(40)
    .millis(5000),
    case(
        "parquet",
        "levels-in-the-bit-packed-encoding",
        "b.parquet",
        "csv",
        Expect::Refuses("invalid-data/parquet-bit-packed-levels"),
        || parquet_level_encoding(4),
    )
    .says("deprecated BIT_PACKED encoding"),
    case(
        "parquet",
        "page-past-1-gib-uncompressed",
        "u.parquet",
        "csv",
        MEMORY,
        || parquet_zstd_page(1 << 30 | 1, 20_000),
    )
    .budget(16384)
    .says("Parquet page requires 1025 MiB; limit is 1024 MiB"),
    case(
        "parquet",
        "page-header-past-16-mib",
        "h.parquet",
        "csv",
        Expect::Refuses("invalid-data/parquet-header-overruns"),
        || parquet_wide_header(17 << 20),
    )
    .says("a page header is damaged")
    .rss(48),
    case(
        "gif",
        "frame-1000-past-the-pixel-copy-ceiling",
        "a.gif",
        "png",
        Expect::Refuses("needs-memory/image-decoder-limits"),
        || gif_frames(1000, 1001),
    )
    .page("1000")
    .says("pixel copies"),
    case(
        "csv",
        "ordinary-control",
        "o.csv",
        "jsonl",
        Expect::Converts,
        || csv_many_columns(3),
    ),
    case(
        "csv",
        "unterminated-quoted-field-64-mib",
        "q.csv",
        "jsonl",
        MEMORY,
        || csv_long_quoted_field(64 << 20),
    )
    .says("delimited-text record")
    .millis(800)
    .rss(105),
    case(
        "csv",
        "unquoted-line-past-64-mib",
        "l.csv",
        "jsonl",
        MEMORY,
        || csv_long_line(72 << 20),
    )
    .says("delimited-text record")
    .millis(800)
    .rss(105),
    case(
        "csv",
        "columns-past-the-budget",
        "c.csv",
        "tsv",
        MEMORY,
        || csv_many_columns(60_000),
    )
    .says("60,000 delimited-text columns"),
    case(
        "csv",
        "columns-past-the-fixed-limit",
        "f.csv",
        "tsv",
        MEMORY,
        || csv_many_columns(104_858),
    )
    .budget(16384)
    .says("104,858 delimited-text columns"),
    case(
        "csv",
        "column-names-past-the-budget",
        "n.csv",
        "tsv",
        MEMORY,
        || csv_wide_names(1_000, 30_000),
    )
    .says("bytes of delimited-text column names")
    .millis(3500),
    case(
        "csv",
        "fifty-thousand-columns",
        "w.csv",
        "tsv",
        Expect::Converts,
        || csv_many_columns(50_000),
    )
    .rss(250)
    .millis(2500),
    case(
        "xlsx",
        "repeated-shared-text-flat-memory",
        "r.xlsx",
        "csv",
        Expect::Converts,
        || xlsx_repeated_shared_text(512 << 10, 100),
    )
    .rss(135)
    .millis(800),
    case(
        "xlsx",
        "declared-uncompressed-size-lie",
        "z.xlsx",
        "csv",
        Expect::Refuses("invalid-data/excel-undecodable"),
        xlsx_declared_size_lie,
    )
    .says("damaged"),
    case(
        "xlsx",
        "sheet-part-declares-past-1-gib",
        "p.xlsx",
        "csv",
        Expect::Refuses("decompression-bomb"),
        || xlsx_sheet_declaring((1 << 30) + 1),
    )
    .says("XML parts"),
    case(
        "xlsx",
        "dimension-whole-grid-few-cells",
        "g.xlsx",
        "csv",
        Expect::Converts,
        xlsx_whole_grid_dimension,
    ),
    case(
        "xlsx",
        "legacy-path-used-range",
        "l.xlsx",
        "csv",
        Expect::Refuses("needs-memory/excel-sheet-too-big"),
        || xlsx_legacy_used_range(380_000),
    )
    .says("spans 97,280,000 cells"),
    case(
        "xlsx",
        "shared-string-entry-past-16-mib",
        "s.xlsx",
        "csv",
        Expect::Refuses("read-failed/workbook-over-limit"),
        || xlsx_shared_entry(17 << 20),
    )
    .says("shared string entry 0 exceeds")
    .rss(48)
    .millis(800),
    case(
        "xlsx",
        "shared-strings-past-the-index-budget",
        "i.xlsx",
        "csv",
        Expect::Refuses("read-failed/workbook-over-limit"),
        || xlsx_shared_entries(4_194_305),
    )
    .says("offset index exceeds")
    .rss(64)
    .millis(2500),
    case(
        "xlsx",
        "distinct-shared-strings-keep-the-cache-bounded",
        "c.xlsx",
        "csv",
        Expect::Converts,
        || xlsx_distinct_shared_strings(600_000),
    )
    .rss(48)
    .millis(20000),
    case("xlsx", "legacy-path-open", "y.xlsx", "csv", MEMORY, || {
        xlsx_legacy_open(100_000, 10_000)
    })
    .says("workbook requires"),
    case(
        "xlsx",
        "inline-cell-past-16-mib",
        "x.xlsx",
        "csv",
        Expect::Refuses("read-failed/workbook-over-limit"),
        || xlsx_inline_cell(17 << 20),
    )
    .says("one sheet cell exceeds")
    .rss(48)
    .millis(800),
    case(
        "xlsx",
        "row-past-the-grid",
        "o.xlsx",
        "csv",
        Expect::Refuses("invalid-data/workbook-damaged"),
        || xlsx_row_past_the_grid(1_048_577),
    )
    .says("row coordinate"),
    case(
        "xlsx",
        "wide-dense-rows-keep-the-batch-bounded",
        "b.xlsx",
        "csv",
        Expect::Converts,
        || xlsx_wide_dense_rows(260, 16_384),
    )
    .rss(110)
    .millis(30000),
    case(
        "xlsx",
        "cells-in-the-far-corners",
        "f.xlsx",
        "csv",
        Expect::Refuses("needs-memory/excel-sheet-extent-too-big"),
        xlsx_far_corners,
    )
    .says("spans 17,179,869,184 cells"),
    case(
        "xlsx",
        "shared-text-of-a-row-past-64-mib",
        "w.xlsx",
        "csv",
        MEMORY,
        || xlsx_shared_text_in_one_row(1 << 20, 65),
    )
    .says("sheet 'S' row 2")
    .rss(110)
    .millis(400),
    case(
        "xlsx",
        "repeated-shared-text-past-1-gib",
        "m.xlsx",
        "csv",
        Expect::Refuses("decompression-bomb"),
        || xlsx_repeated_shared_text(1 << 20, 1_100),
    )
    .says("copied from repeated shared strings")
    .millis(4700),
    case(
        "docx",
        "declared-uncompressed-size-lie",
        "z.docx",
        "md",
        REFUSED,
        docx_declared_size_lie,
    )
    .says("ZIP64 sentinel"),
    case(
        "docx",
        "entry-past-its-expansion-ratio",
        "r.docx",
        "md",
        REFUSED,
        docx_entry_past_its_ratio,
    )
    .says("declared ZIP entry expansion"),
    case(
        "docx",
        "expansion-disagrees-with-declared-size",
        "a.docx",
        "md",
        REFUSED,
        docx_expansion_disagrees_with_size,
    )
    .says("actual expanded bytes disagree"),
    case(
        "docx",
        "entry-past-the-256-mib-cap",
        "b.docx",
        "md",
        REFUSED,
        docx_entry_past_the_entry_cap,
    )
    .says("268435456 limit"),
    case(
        "docx",
        "table-padded-past-the-node-limit",
        "t.docx",
        "md",
        REFUSED,
        || docx_padded_table(1_000, 2_000),
    )
    .says("DOCX model nodes is 4002000"),
    case(
        "zstd",
        "blank-lines-past-the-expansion-floor",
        "z.csv.zst",
        "tsv",
        Expect::Refuses("decompression-bomb"),
        || zstd_blank_lines(640),
    )
    .says("safety limit")
    .millis(400),
    case(
        "gzip",
        "blank-lines-past-the-expansion-floor",
        "z.csv.gz",
        "tsv",
        Expect::Refuses("decompression-bomb"),
        || gzip_blank_lines(325_000),
    )
    .says("safety limit")
    .millis(1000),
    case(
        "bzip2",
        "blank-lines-past-the-expansion-floor",
        "z.csv.bz2",
        "tsv",
        Expect::Refuses("decompression-bomb"),
        || bzip2_blank_lines(2),
    )
    .says("safety limit")
    .millis(2500),
    case(
        "xz",
        "dictionary-of-one-gib",
        "d.csv.xz",
        "tsv",
        Expect::Refuses("needs-memory/decoder-memory-limit"),
        || xz_declaring_dictionary(36),
    )
    .says("xz"),
    case(
        "webp",
        "decode-past-the-allocation-cap",
        "a.webp",
        "png",
        Expect::Refuses("needs-memory/image-decoder-limits"),
        || webp_lossless(16_383, 16_383),
    ),
    case(
        "bmp",
        "declared-two-billion-square",
        "b.bmp",
        "png",
        TOO_WIDE,
        || bmp(i32::MAX, i32::MAX),
    ),
    case(
        "sqlite",
        "control",
        "c.sqlite",
        "csv",
        Expect::Converts,
        || sqlite_blob_declaring(8),
    ),
    case(
        "sqlite",
        "blob-declaring-100-mib",
        "b.sqlite",
        "csv",
        MEMORY,
        || sqlite_blob_declaring(100 << 20),
    )
    .says("SQLite column 'v'"),
    case(
        "png",
        "declared-two-billion-square",
        "p.png",
        "jpeg",
        TOO_WIDE,
        || png(i32::MAX as u32, i32::MAX as u32),
    ),
    case(
        "png",
        "estimate-past-one-gib",
        "e.png",
        "jpeg",
        Expect::Refuses("needs-memory/image-header-too-big"),
        || png_with_data(20_000, 14_000),
    ),
    case(
        "png",
        "decode-past-the-allocation-cap",
        "a.png",
        "jpeg",
        Expect::Refuses("needs-memory/image-decoder-limits"),
        || png_with_data(16_000, 16_000),
    ),
    case(
        "png",
        "gif-working-memory-past-the-cap",
        "w.png",
        "gif",
        Expect::Refuses("needs-memory/image-decoder-limits"),
        || png_gray_zeros(9_500, 9_500),
    )
    .says("as GIF needs")
    .budget(400)
    .rss(130)
    .millis(600),
    case(
        "gif",
        "declared-65535-square",
        "g.gif",
        "png",
        TOO_WIDE,
        || gif(65535, 65535),
    ),
    case(
        "jpeg",
        "declared-65535-square",
        "j.jpg",
        "png",
        Expect::Refuses("invalid-data/image-damaged"),
        || jpeg(65535, 65535),
    ),
    case(
        "tiff",
        "declared-two-billion-wide",
        "t.tiff",
        "png",
        TOO_WIDE,
        || tiff(i32::MAX as u32, 1),
    ),
    case("ods", "control", "c.ods", "csv", Expect::Converts, || {
        ods_repeated_cells(1, 1)
    }),
    case(
        "ods",
        "repeated-cells-whole-grid",
        "g.ods",
        "csv",
        Expect::Refuses("needs-memory/excel-sheet-too-big"),
        || ods_repeated_cells(1_048_576, 16_384),
    )
    .says("declares 17,179,869,184 cells"),
    case(
        "ods",
        "repeated-long-text",
        "t.ods",
        "csv",
        Expect::Refuses("needs-memory/excel-sheet-too-big"),
        || ods_repeated_text(3_000, 32_000),
    )
    .says("declares 3,000 cells"),
    case(
        "ods",
        "content-past-64-mib",
        "p.ods",
        "csv",
        Expect::Refuses("needs-memory/ods-refused"),
        || ods_content_past(65 << 20),
    )
    .says("ODS dimension pre-flight limit")
    .budget(128)
    .millis(1500),
    case("xlsb", "control", "c.xlsb", "csv", Expect::Converts, || {
        xlsb(&[xlsb_row(0), xlsb_number(0, 1.0)])
    }),
    case(
        "xlsb",
        "row-past-the-grid-reads-as-empty",
        "o.xlsb",
        "csv",
        Expect::Refuses("empty-input/sheet-is-empty"),
        || xlsb(&[xlsb_row(1_048_577), xlsb_number(0, 1.0)]),
    )
    .says("is empty"),
    case(
        "xlsb",
        "row-past-the-grid-adds-no-cells",
        "g.xlsb",
        "csv",
        Expect::Converts,
        || {
            xlsb(&[
                xlsb_row(0),
                xlsb_number(0, 1.0),
                xlsb_number(255, 2.0),
                xlsb_row(1),
                xlsb_number(0, 3.0),
                xlsb_row(1_048_577),
                xlsb_number(0, 4.0),
            ])
        },
    ),
    case(
        "xlsb",
        "text-cell-past-1-mib",
        "t.xlsb",
        "csv",
        Expect::Refuses("invalid-data/excel-undecodable"),
        || xlsb(&[xlsb_row(0), xlsb_text_cell(0, 2 << 20)]),
    )
    .says("probably damaged"),
    case("xls", "control", "c.xls", "csv", Expect::Converts, || {
        xls(0, 0, 0, &[(0, 0)])
    }),
    case(
        "xls",
        "dimensions-whole-grid",
        "g.xls",
        "csv",
        Expect::Refuses("needs-memory/excel-sheet-too-big"),
        || xls(0, 65_535, 255, &[(0, 0)]),
    )
    .says("declares 16,777,216 cells"),
    case(
        "xls",
        "repeated-long-shared-text",
        "t.xls",
        "csv",
        Expect::Refuses("needs-memory/excel-sheet-too-big"),
        || xls_shared_text(32_000, 2_100),
    )
    .says("spans 2,100 cells"),
    case(
        "orc",
        "empty-file-control",
        "c.orc",
        "csv",
        Expect::Refuses("empty-input"),
        || orc(None, 0),
    )
    .says("contains no data"),
    case(
        "orc",
        "footer-past-64-mib",
        "f.orc",
        "csv",
        Expect::Refuses("invalid-data/read-refused"),
        || orc(Some(70 << 20), 0),
    )
    .says("67108864-byte limit"),
    case(
        "orc",
        "stripes-past-the-count-limit",
        "s.orc",
        "csv",
        Expect::Refuses("invalid-data/read-refused"),
        || orc_empty_stripes((1 << 20) + 1),
    )
    .says("lists 1048577 stripes"),
    case(
        "orc",
        "types-past-the-budget",
        "t.orc",
        "csv",
        MEMORY,
        || orc_types(400_000),
    )
    .says("ORC type list"),
    case(
        "orc",
        "stripe-past-the-budget",
        "d.orc",
        "csv",
        MEMORY,
        || orc_stripe(48 << 20),
    )
    .budget(128)
    .says("ORC stripe"),
    case(
        "arrow-ipc",
        "buffer-declaring-4-gib-decompressed",
        "c.arrow",
        "csv",
        Expect::Refuses("needs-memory/batch-over-budget"),
        || arrow_compressed(4 << 30),
    )
    .says("decompresses to 4096 MiB"),
    case(
        "arrow-ipc",
        "delta-of-a-trillion-entries",
        "d.arrow",
        "csv",
        MEMORY,
        || arrow_delta(1 << 40),
    )
    .says("delta dictionary copying"),
    case(
        "arrow-ipc",
        "footer-length-lie",
        "f.arrow",
        "csv",
        Expect::Refuses("invalid-data/arrow-ipc-damaged"),
        || arrow_footer_lie(i32::MAX),
    )
    .says("footer length is out of range"),
    case("pdf", "control", "c.pdf", "md", Expect::Converts, || {
        pdf_text_pages(1)
    }),
    case("pdf", "pages-past-10000", "p.pdf", "md", REFUSED, || {
        pdf_text_pages(10_001)
    })
    .says("above the 10000 limit")
    .rss(50)
    .millis(4000),
    case(
        "pdf",
        "stream-inflates-past-256-mib",
        "s.pdf",
        "md",
        REFUSED,
        || pdf_inflating_stream(300 << 20),
    )
    .says("above the 268435456 limit")
    .rss(360)
    .millis(1000),
    case(
        "pdf",
        "content-past-200000-tokens",
        "t.pdf",
        "md",
        REFUSED,
        || pdf_content_operators(200_001),
    )
    .says("more than 200,000 content tokens"),
    case(
        "pdf",
        "object-stream-inflates-past-its-share",
        "o.pdf",
        "md",
        REFUSED,
        || pdf_inflating_object_stream(4 << 20),
    )
    .says("above the 1267320 limit"),
    case(
        "pdf",
        "object-stream-member-past-256-kib",
        "m.pdf",
        "md",
        REFUSED,
        || pdf_object_stream_member(300_000),
    )
    .says("object stream member bytes"),
];
