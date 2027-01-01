use clap::{Parser, Subcommand, ValueEnum};
use std::num::NonZeroU32;
use std::path::PathBuf;

use iqleb_core::{Codec, OutputFormat, DEFAULT_ROW_GROUP_SIZE};

pub mod addons_args;
pub mod column_types;
pub mod target;
pub mod values;

#[derive(Parser)]
#[command(
    name = "iqleb",
    version,
    about = "Flip a data file from one format to another, on your machine."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
pub enum Command {
    /// Convert one or more files to another format (each written next to its
    /// input unless -o/--output-dir is given)
    Convert {
        #[arg(
            required = true,
            help = format!(
                "Input files or glob patterns ({}, optionally .gz/.zst/.zstd/.bz2/.xz/.lzma for the tabular text formats), or '-' for stdin",
                iqleb_core::INPUT_EXTENSIONS
                    .iter()
                    .map(|extension| format!(".{extension}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        )]
        inputs: Vec<PathBuf>,
        /// Output file path; only valid with a single input. A CSV, TSV, PSV,
        /// delimited text, JSON or JSONL path ending in .gz, .zst, .zstd, .bz2,
        /// .xz or .lzma is compressed with that codec (defaults to the input's
        /// new extension)
        #[arg(short, long, conflicts_with = "output_dir")]
        output: Option<PathBuf>,
        /// Compression for CSV, TSV, PSV, delimited text, JSON and JSONL
        /// outputs: none, gzip, zstd, bzip2, xz or lzma. The canonical suffix
        /// is appended to each destination.
        #[arg(long, value_enum)]
        output_compression: Option<OutputCompression>,
        /// Write every output into this directory instead of beside its
        /// input, keeping each input's file stem; mutually exclusive with
        /// -o/--output
        #[arg(long)]
        output_dir: Option<PathBuf>,
        /// Keep folder structure: write each output under --output-dir at its
        /// input's path relative to this one source root. Every input must lie
        /// inside the root; run one root at a time. Requires --output-dir
        #[arg(long, requires = "output_dir")]
        source_root: Option<PathBuf>,
        /// Target format; defaults to parquet for tabular inputs, csv for
        /// parquet inputs, png for images, markdown for DOCX, and docx for
        /// PDF/Markdown documents. Images also convert to pdf. Accepts ndjson for jsonl, feather for arrow,
        /// and md for markdown. Plain text is never a default: name `plain-text` or a .txt output.
        /// Default output filenames use canonical extensions (.jsonl, .arrow).
        #[arg(long, value_parser = target::TargetParser, ignore_case = true)]
        to: Option<Target>,
        /// Parquet compression codec: snappy, zstd, zstd:<1-22>, gzip, lz4 or none
        #[arg(long, default_value = "snappy")]
        codec: Codec,
        /// Parquet row-group size (1,024 – 10,000,000)
        #[arg(long, default_value_t = DEFAULT_ROW_GROUP_SIZE, value_parser = values::row_group_size, allow_negative_numbers = true)]
        row_group_size: usize,
        /// --sheet, --table, --record, --page and --message are one option under five spellings:
        /// the workbook sheet, SQLite table, or image frame/TIFF page to
        /// read: name, zero-based index, or 'all' for one
        /// output per sheet/table/frame/page (report-Sheet1.parquet, app-users.parquet,
        /// anim-1.png, …). 'all' is reserved (fan-out) in any letter case unless a
        /// sheet or table has exactly that name (ALL, All), which then wins; a
        /// sheet literally named 'all' is reached by index; a value made of digits is matched
        /// against the names first and otherwise used as a zero-based index.
        /// An XML file's record element is named with --record (as --table);
        /// without it the root's children must all be the same element.
        /// A mailbox (.mbox) has one message per output: --message all writes
        /// mailbox-0001.md, mailbox-0002.md, … and --message takes a name such as
        /// 0002 (the second message) or a zero-based index such as 1.
        /// An image's frames/pages are numbered, so --page takes a
        /// number or 'all', never a name. A PDF's tables are selected for CSV,
        /// TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS output: --table p1-t1
        /// is the first table on page 1. Any other input (CSV, JSON, Parquet,
        /// DOCX, Markdown, ...), and a PDF converted to any other format, has
        /// nothing to select, so a selector is refused for it before anything
        /// is converted; in a batch only that input fails
        #[arg(long, visible_aliases = ["table", "record", "page", "message"])]
        sheet: Option<String>,
        /// Convert up to N files concurrently and use up to N Parquet row-group
        /// encoders per conversion (encoder count capped at four)
        #[arg(short, long, value_parser = values::jobs, allow_negative_numbers = true)]
        jobs: Option<usize>,
        /// After writing, re-read the output and confirm its row and column
        /// counts match what Iqleb read from the input. The check cannot show
        /// content that Iqleb did not read, which the conversion notes report
        /// when Iqleb knows of it.
        /// `--verify=values` also compares every value, null and column type of
        /// a Parquet or Arrow IPC output, and every row of a table split over
        /// Excel sheets, before it is published; other targets are refused.
        /// Image and tabular inputs are verified; a document input is refused
        /// before anything is converted
        #[arg(
            long,
            value_enum,
            num_args = 0..=1,
            require_equals = true,
            default_missing_value = "counts",
            value_name = "LEVEL"
        )]
        verify: Option<VerifyLevel>,
        /// Refuse a conversion that would lose fidelity (precision, null or
        /// empty-string distinctions, column types, transparency, colour
        /// profile) instead of finishing with a note. The refusal happens
        /// before anything is published, so an existing output survives.
        /// Cannot be combined with output to stdout
        #[arg(long)]
        fail_on_loss: bool,
        /// Replace an existing output file. Without this flag a conversion whose
        /// output already exists fails and leaves that file as it is. Conflicts
        /// with --skip-existing
        #[arg(long, conflicts_with = "skip_existing")]
        overwrite: bool,
        /// Leave an existing output file alone and skip that conversion
        /// instead of failing
        #[arg(long)]
        skip_existing: bool,
        /// Print what would be converted, where each output would go, and
        /// which inputs would be skipped or refused, without writing anything
        /// or creating any folder; exits 1 if any input would be refused
        #[arg(long)]
        dry_run: bool,
        /// Emit one JSON summary object on stdout instead of a line per file
        /// (for scripts) — same idea as `inspect --json`
        #[arg(long)]
        json: bool,
        /// CSV/TSV/PSV/TXT: field delimiter to use instead of the extension's comma, tab or pipe, or the .txt sniff (e.g. ';' or '\t')
        #[arg(long, value_parser = values::marker_text("--delimiter"))]
        delimiter: Option<String>,
        /// CSV/TSV/PSV/TXT: quote character to use instead of double quote (for example, a single quote)
        #[arg(long, value_parser = values::marker_text("--quote"))]
        quote: Option<String>,
        /// CSV/TSV/PSV/TXT: escape character, used only inside quoted fields, where it is dropped and the next character kept as is (for example, a backslash: "C:\temp\new" reads as C:tempnew)
        #[arg(long, value_parser = values::marker_text("--escape"))]
        escape: Option<String>,
        /// CSV/TSV/PSV/TXT: ignore records that begin with this comment marker (e.g. '#')
        #[arg(long, value_parser = values::marker_text("--comment"))]
        comment: Option<String>,
        /// CSV/TSV/PSV/TXT: treat the first row as data, not a header (columns become column_1, …)
        #[arg(long)]
        no_header: bool,
        /// CSV/TSV/PSV/TXT: skip type inference and read every column as text
        #[arg(long)]
        all_strings: bool,
        /// CSV/TSV/PSV/TXT: read column NAME as TYPE (text, int64, float64, boolean, date32 or timestamp; any letter case) instead of inferring it. Repeatable. NAME is everything before the last '='; overrides --schema-file and --all-strings for that column. A value that does not fit keeps the whole column as the original text, with a note
        #[arg(long, value_name = "NAME=TYPE", value_parser = column_types::parse_mapping)]
        column_type: Vec<(String, iqleb_core::ColumnType)>,
        /// CSV/TSV/PSV/TXT: read column types from a local UTF-8 JSON file of at most 1 MiB, {"version": 1, "columns": {"id": "text"}}; --column-type overrides it
        #[arg(long, value_name = "PATH")]
        schema_file: Option<PathBuf>,
        /// TXT, DAT and FWF: read the file as fixed-width text with this column layout — widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23. Nothing is guessed. Widths count characters, padding spaces are trimmed from each field, and the first line is the header unless --no-header is given. Cells are text; --column-type declares types
        #[arg(long, value_name = "LAYOUT", value_parser = values::fixed_widths, conflicts_with_all = ["delimiter", "quote", "escape", "comment"])]
        fixed_widths: Option<std::sync::Arc<iqleb_core::FixedWidths>>,
        /// CSV/TSV/PSV/TXT/FWF, DBF, Shapefile, SAS transport, and captions (SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD, TTML): text encoding of the input — utf-8, utf-16le, utf-16be, windows-1252, gbk and big5 (not for DBF, Shapefile or SAS transport) or a single-byte code page (cp437, cp720, cp737, cp850, cp852, cp857, cp860-cp866, windows-874, windows-1250, windows-1251, windows-1253 to windows-1257, iso-8859-6).
        /// Without it, UTF-8 is read and a UTF-16 byte order mark is recognised; a byte order mark that contradicts the setting is refused. An uncompressed delimited, fixed-width, plain-text or caption file (not TTML) that is not UTF-8 is read as windows-1252 or windows-1256 when its bytes show which. A DBF table takes its code page from the language driver byte, and a Shapefile from its .cpg file first; one that Iqleb does not map is refused unless this is given. SAS transport text outside ASCII is refused unless this is given. UTF-16 never applies to DBF, Shapefile or SAS transport
        #[arg(long, value_enum)]
        input_encoding: Option<CliInputEncoding>,
        /// Tabular delimited-text output: field delimiter to write (e.g. ';' or '\t')
        #[arg(long, value_parser = values::output_delimiter)]
        output_delimiter: Option<String>,
        /// Tabular delimited output: omit the header row
        #[arg(long)]
        output_no_header: bool,
        /// Tabular delimited output: line ending (lf or crlf)
        #[arg(long, visible_alias = "output-line-ending")]
        line_ending: Option<CliLineEnding>,
        /// Images: JPEG quality, 1–100. Ignored by the lossless encoders and
        /// by every tabular target — the spreadsheet equivalent is --codec
        #[arg(long, default_value_t = iqleb_core::DEFAULT_IMAGE_QUALITY, value_parser = values::quality, allow_negative_numbers = true)]
        quality: u8,
        /// Images: preserve decoded sample depth and channels. Rejects JPEG,
        /// GIF and unsupported layouts, including 16-bit BMP/WebP output
        #[arg(long)]
        lossless: bool,
        /// Images: drop EXIF — GPS coordinates, camera serial, capture time —
        /// from the output. Already the behaviour of every image conversion;
        /// pass it to state the requirement. Orientation is applied to the
        /// pixels either way, so nothing is saved rotated. The ICC colour
        /// profile is kept in PNG, JPEG, WebP and TIFF output. Videos: leave out
        /// the location, camera and device tags; titles and other descriptive
        /// tags stay. Documents: drop the same data from the JPEG, PNG and
        /// WebP pictures copied from the input
        #[arg(long)]
        strip_metadata: bool,
        /// Images: PNG encoding effort preset (default, fast, best). Omitting
        /// it writes the same bytes as fast; default is a different, usually
        /// smaller encoding, and best is the smallest and slowest. Ignored by
        /// other image formats and tabular targets
        #[arg(long, value_parser = values::png_preset_text)]
        png_preset: Option<String>,
        /// Images: write a JPEG of at most this size (bytes, or with a KB, MB,
        /// GB, KiB, MiB or GiB suffix), using the highest quality that fits.
        /// Never resizes or crops, and fails without writing when even
        /// quality 1 is too large. Incompatible with --quality and --lossless
        #[arg(long, value_name = "SIZE", value_parser = values::max_size_text, allow_negative_numbers = true, conflicts_with_all = ["quality", "lossless"])]
        max_size: Option<String>,
        /// SVG input: draw the picture at this size instead of its own, as a
        /// scale (2x, 1.5x; 0.125x to 64x) or a target width or height in
        /// pixels (800w, 600h). The renderer draws at the new scale and the
        /// recorded resolution follows it (2x records 192 dpi). Refused for
        /// any input that is not an SVG
        #[arg(long, value_name = "SIZE", value_parser = values::svg_size_text)]
        svg_size: Option<String>,
        /// Presentation (PPTX) to PNG or JPG: resolution of each slide image
        /// in pixels per inch of slide size, from 36 to 600 (default 96). A
        /// 13.33 by 7.5 inch slide is 1280 by 720 pixels at 96. Refused for
        /// any other input
        #[arg(long, value_name = "DPI", allow_negative_numbers = true, value_parser = values::slide_dpi)]
        dpi: Option<u32>,
        /// Presentation (PPTX) to PNG or JPG with --page all: keep the slide
        /// images already written when a later slide fails or the run is
        /// cancelled, and write the slides whose names are free when another
        /// slide image already exists. Without it a run that fails leaves none
        /// of its images behind. Files that existed before the run are never
        /// removed
        #[arg(long)]
        keep_partial: bool,
        /// FLAC output: compression level, 0 (fastest, largest) to 8
        /// (slowest, smallest); the audio is identical at every level. FLAC to
        /// FLAC is converted only when this, --sample-rate or --channels is
        /// given. Ignored by every other target
        #[arg(long, value_name = "LEVEL", allow_negative_numbers = true, value_parser = values::whole_in("--flac-level", 0u8..=8, "from 0 to 8"))]
        flac_level: Option<u8>,
        /// Audio output: sample rate in Hz to write instead of the source's,
        /// 1000 to 768000. Omitting it keeps the source rate; a changed rate
        /// is reported as a note. Setting it also allows output in the
        /// input's own format, such as WAV to WAV. Ignored by every non-audio
        /// target
        #[arg(long, value_name = "HZ", allow_negative_numbers = true, value_parser = values::whole_in("--sample-rate", iqleb_core::audio::MIN_SAMPLE_RATE..=iqleb_core::audio::MAX_SAMPLE_RATE, "of Hz from 1,000 to 768,000"))]
        sample_rate: Option<u32>,
        /// Audio output: number of channels to write instead of the source's.
        /// Mono and stereo convert into each other; any other change is
        /// refused. Omitting it keeps the source layout; a change is reported
        /// as a note. Setting it also allows output in the input's own format.
        /// Ignored by every non-audio target
        #[arg(long, value_name = "N", allow_negative_numbers = true, value_parser = values::whole_in("--channels", 1..=iqleb_core::audio::MAX_CHANNELS, "from 1 to 32"))]
        channels: Option<u16>,
        /// Audio output: quality preset (small, balanced, high) for an encoder
        /// that declares presets. WAV, AIFF, FLAC, M4A, CAF and AU have none
        /// and refuse it. Ignored by every non-audio target
        #[arg(
            long,
            value_enum,
            ignore_case = true,
            value_name = "PRESET",
            conflicts_with = "bitrate"
        )]
        audio_quality: Option<CliAudioQuality>,
        /// Audio output: bitrate in kbps for an encoder that declares a
        /// bitrate range. WAV, AIFF, FLAC, M4A, CAF and AU have none and
        /// refuse it. Ignored by every non-audio target
        #[arg(long, value_name = "KBPS", allow_negative_numbers = true, value_parser = clap::value_parser!(u32).range(1..))]
        bitrate: Option<u32>,
        /// AU output: sample encoding. pcm (the default) keeps the source bit
        /// depth; mulaw and alaw write 16-bit G.711 telephony audio, which is
        /// lossy. Ignored by every other target
        #[arg(long, value_enum, ignore_case = true, value_name = "ENCODING")]
        au_encoding: Option<CliAuEncoding>,
        /// Video input: copy this stream as the video track instead of the
        /// first video stream. N counts every stream of the container from 0,
        /// as `inspect` lists them. Selecting is not editing: the packets are
        /// copied unchanged and every stream left out is listed in the report.
        /// Refused when stream N does not exist or is not a video stream, and
        /// for any input that is not a video
        #[arg(long, value_name = "N", allow_negative_numbers = true)]
        video_stream: Option<usize>,
        /// Video input: copy this stream as the audio track instead of the
        /// first audio stream. N counts every stream of the container from 0,
        /// as `inspect` lists them. Refused when stream N does not exist or is
        /// not an audio stream, and for any input that is not a video
        #[arg(long, value_name = "N", allow_negative_numbers = true)]
        audio_stream: Option<usize>,
        /// MicroDVD input and output: the frame rate in frames per second, as
        /// a number (25, 23.976) or a fraction (24000/1001). MicroDVD times
        /// are frame numbers, so writing MicroDVD always needs it and reading
        /// needs it when the file has no first entry such as {1}{1}23.976
        /// declaring the rate; a rate the file declares wins. Refused without
        /// it, never guessed, and ignored by every other conversion. Frame
        /// rates are not converted: cue times keep their milliseconds
        #[arg(long, value_name = "FPS", allow_negative_numbers = true, value_parser = values::frame_rate)]
        frame_rate: Option<f64>,
        /// Archive and compressed-file output: compression level; entry
        /// contents are identical at every level. ZIP, TAR.GZ, GZIP, XZ and
        /// 7z take 0 (stored or fastest, largest) to 9 (slowest, smallest),
        /// TAR.ZST and ZSTD take 1 to 19, TAR.BZ2 and BZIP2 take 1 to 9; TAR
        /// and LZ4 have no level. Archives of the same format are repacked
        /// only when this is given. Ignored by every other target
        #[arg(long, value_name = "LEVEL", allow_negative_numbers = true, value_parser = values::whole_in("--archive-level", 0u8..=19, "from 0 to 19"))]
        archive_level: Option<u8>,
        #[arg(
            long,
            value_enum,
            ignore_case = true,
            help = "PDF output: page size — original (each page the image's own size; A4 for a table), a4 or letter. A4 and Letter pages turn landscape for wide images and wide tables, and an image is scaled to fit and centred"
        )]
        page_size: Option<CliPageSize>,
        #[arg(
            long,
            value_name = "MM",
            value_parser = values::margin,
            allow_negative_numbers = true,
            help = format!(
                "PDF output: blank margin around each image or table, in millimetres (0–{}; default 0)",
                iqleb_core::MAX_PDF_MARGIN_MM
            )
        )]
        margin: Option<u32>,
        #[arg(
            long,
            value_enum,
            ignore_case = true,
            help = "PDF output of a table: page orientation — auto (landscape when the columns are wider than a portrait page; default), portrait or landscape. Images ignore it"
        )]
        orientation: Option<CliOrientation>,
        #[arg(
            long,
            help = "PDF output of a table: print the header row on the first page of each column band only, not on every page. Images ignore it"
        )]
        no_repeat_header: bool,
        #[arg(
            long,
            help = "PDF output with --sheet all: write one PDF per sheet, table or frame instead of one PDF with every sheet in order, each under its name"
        )]
        split_sheets: bool,
        #[arg(
            long,
            help = "Excel output: continue on the next sheet when a sheet is full, or after N data rows with --split-rows=N, repeating the header row. Without it a table above 1,048,575 data rows is refused",
            num_args = 0..=1,
            require_equals = true,
            default_missing_value = "1048575",
            value_name = "N",
            value_parser = values::split_rows,
            allow_negative_numbers = true,
            conflicts_with = "combine"
        )]
        split_rows: Option<NonZeroU32>,
        #[arg(
            long,
            help = "Excel output: write one sheet for each value of this column, named after the value. Takes a column name, or a zero-based index when no column has that name",
            value_name = "COLUMN",
            conflicts_with_all = ["split_rows", "combine"]
        )]
        split_by: Option<String>,
        #[arg(
            long,
            value_enum,
            ignore_case = true,
            help = "PDF output from an SVG: vector (default; paths, gradients and clips stay sharp when enlarged) or image (the drawing as one picture per page)"
        )]
        svg_pdf: Option<CliSvgPdf>,
        #[arg(
            long,
            requires = "output",
            conflicts_with_all = ["output_dir", "source_root", "verify", "max_size"],
            help = "Put every input image into the one file named by -o: a PDF with one page per image (each TIFF page and, with --page all, each animation frame on its own page), in the order the inputs are given, or, for -o ending .ico or .icns, one icon holding every image, smallest first, each image already a size the icon allows"
        )]
        combine: bool,
        #[arg(
            long,
            value_parser = values::input_format,
            help = format!(
                "Input format for stdin ('-'), which has no extension to sniff, or the token that reads file inputs as that format whatever their extension (needs -o or --output-dir; html-tables reads an HTML page's tables). Supported input extensions: {}.",
                iqleb_core::INPUT_EXTENSIONS.join(", ")
            )
        )]
        from: Option<String>,
    },
    /// Print a file's schema, row count, per-column statistics and a small
    /// sample — or a bounded semantic PDF/DOCX/Markdown report — without modifying it
    Inspect {
        #[arg(
            long,
            help = "Print only fixed words and counts for a problem report. Use with the input path alone"
        )]
        structure: bool,
        /// Input file
        input: PathBuf,
        /// Excel sheet — or SQLite table, as --table — to read, by name or
        /// zero-based index. 'all' is reserved in any letter case unless a sheet
        /// or table has exactly that name (ALL, All), which then wins; a sheet
        /// literally named 'all' is reached by index; a value made of digits is matched
        /// against the names first and otherwise used as a zero-based index.
        /// An image takes a frame number within range; any other input without sheets or tables
        /// (CSV, Parquet, PDF, DOCX, Markdown, ...) refuses it.
        #[arg(long, visible_aliases = ["table", "record", "message"])]
        sheet: Option<String>,
        /// List sheet names (or SQLite table names) with zero-based indices
        /// without sampling rows or statistics
        #[arg(
            long,
            visible_alias = "list-tables",
            conflicts_with_all = [
                "sheet",
                "delimiter",
                "quote",
                "escape",
                "comment",
                "no_header",
                "all_strings",
                "input_encoding",
                "fixed_widths",
                "column_type",
                "schema_file",
                "split_rows",
                "split_by",
            ]
        )]
        list_sheets: bool,
        /// Emit the inspection as a single JSON object on stdout (for scripts)
        #[arg(long)]
        json: bool,
        /// CSV/TSV/PSV/TXT: field delimiter to use instead of the extension's comma, tab or pipe, or the .txt sniff (e.g. ';' or '\t')
        #[arg(long, value_parser = values::marker_text("--delimiter"))]
        delimiter: Option<String>,
        /// CSV/TSV/PSV/TXT: quote character to use instead of double quote (for example, a single quote)
        #[arg(long, value_parser = values::marker_text("--quote"))]
        quote: Option<String>,
        /// CSV/TSV/PSV/TXT: escape character, used only inside quoted fields, where it is dropped and the next character kept as is (for example, a backslash: "C:\temp\new" reads as C:tempnew)
        #[arg(long, value_parser = values::marker_text("--escape"))]
        escape: Option<String>,
        /// CSV/TSV/PSV/TXT: ignore records that begin with this comment marker (e.g. '#')
        #[arg(long, value_parser = values::marker_text("--comment"))]
        comment: Option<String>,
        /// CSV/TSV/PSV/TXT: treat the first row as data, not a header
        #[arg(long)]
        no_header: bool,
        /// CSV/TSV/PSV/TXT: skip type inference and report every column as text
        #[arg(long)]
        all_strings: bool,
        /// CSV/TSV/PSV/TXT: read column NAME as TYPE (text, int64, float64, boolean, date32 or timestamp; any letter case) instead of inferring it. Repeatable. NAME is everything before the last '='; overrides --schema-file and --all-strings for that column. A value that does not fit keeps the whole column as the original text, with a note
        #[arg(long, value_name = "NAME=TYPE", value_parser = column_types::parse_mapping)]
        column_type: Vec<(String, iqleb_core::ColumnType)>,
        /// CSV/TSV/PSV/TXT: read column types from a local UTF-8 JSON file of at most 1 MiB, {"version": 1, "columns": {"id": "text"}}; --column-type overrides it
        #[arg(long, value_name = "PATH")]
        schema_file: Option<PathBuf>,
        /// TXT, DAT and FWF: read the file as fixed-width text with this column layout — widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23. Nothing is guessed. Widths count characters, padding spaces are trimmed from each field, and the first line is the header unless --no-header is given. Cells are text; --column-type declares types
        #[arg(long, value_name = "LAYOUT", value_parser = values::fixed_widths, conflicts_with_all = ["delimiter", "quote", "escape", "comment"])]
        fixed_widths: Option<std::sync::Arc<iqleb_core::FixedWidths>>,
        /// CSV/TSV/PSV/TXT/FWF, DBF, Shapefile, SAS transport, and captions (SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD, TTML): text encoding of the input — utf-8, utf-16le, utf-16be, windows-1252, gbk and big5 (not for DBF, Shapefile or SAS transport) or a single-byte code page (cp437, cp720, cp737, cp850, cp852, cp857, cp860-cp866, windows-874, windows-1250, windows-1251, windows-1253 to windows-1257, iso-8859-6).
        /// Without it, UTF-8 is read and a UTF-16 byte order mark is recognised; a byte order mark that contradicts the setting is refused. An uncompressed delimited, fixed-width, plain-text or caption file (not TTML) that is not UTF-8 is read as windows-1252 or windows-1256 when its bytes show which. A DBF table takes its code page from the language driver byte, and a Shapefile from its .cpg file first; one that Iqleb does not map is refused unless this is given. SAS transport text outside ASCII is refused unless this is given. UTF-16 never applies to DBF, Shapefile or SAS transport
        #[arg(long, value_enum)]
        input_encoding: Option<CliInputEncoding>,
        #[arg(
            long,
            help = "Also read the whole table and list the sheets that 'convert --to xlsx' with the same option would write, with their names and row counts",
            num_args = 0..=1,
            require_equals = true,
            default_missing_value = "1048575",
            value_name = "N",
            value_parser = values::split_rows,
            allow_negative_numbers = true
        )]
        split_rows: Option<NonZeroU32>,
        #[arg(
            long,
            help = "Also read the whole table and list the sheets that 'convert --to xlsx --split-by' would write for this column, with their names and row counts",
            value_name = "COLUMN",
            conflicts_with = "split_rows"
        )]
        split_by: Option<String>,
    },
    /// List supported input formats, accepted extensions and conversion targets
    Formats {
        /// Emit the format catalog as a single JSON object on stdout (for scripts)
        #[arg(long)]
        json: bool,
    },
    /// List, enable and remove add-ons: separate programs you install yourself
    /// that convert formats Iqleb does not convert itself
    Addons {
        #[command(subcommand)]
        command: addons_args::AddonsCommand,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum VerifyLevel {
    Counts,
    Values,
}

pub use target::Target;

#[derive(Clone, Copy, ValueEnum)]
pub enum TargetFormat {
    Parquet,
    #[value(alias = "feather")]
    Arrow,
    Csv,
    Tsv,
    Psv,
    DelimitedText,
    Json,
    #[value(alias = "ndjson")]
    Jsonl,
    #[value(alias = "mpk")]
    Msgpack,
    Bson,
    Cbor,
    Xlsx,
    Ods,
    Geojson,
    Gpx,
    Kml,
    Kmz,
    Docx,
    #[value(alias = "md")]
    Markdown,
    PlainText,
    Html,
    Epub,
    Pptx,
    Odt,
    Png,
    #[value(alias = "jpg", alias = "jfif")]
    Jpeg,
    Bmp,
    #[value(alias = "tif")]
    Tiff,
    Webp,
    Gif,
    Tga,
    #[value(alias = "pgm", alias = "ppm", alias = "pam")]
    Pnm,
    Qoi,
    Ico,
    Icns,
    Pdf,
    #[value(alias = "wave")]
    Wav,
    #[value(alias = "aif")]
    Aiff,
    Flac,
    M4a,
    Caf,
    Au,
    Srt,
    #[value(alias = "webvtt")]
    Vtt,
    Ass,
    Ssa,
    #[value(alias = "dfxp")]
    Ttml,
    Sbv,
    #[value(name = "microdvd")]
    MicroDvd,
    Lrc,
    Zip,
    Tar,
    #[value(name = "tar.gz", alias = "tgz")]
    TarGz,
    #[value(name = "tar.zst", alias = "tzst")]
    TarZst,
    #[value(name = "tar.xz", alias = "txz")]
    TarXz,
    #[value(name = "tar.bz2", alias = "tbz2")]
    TarBz2,
    Gz,
    Zst,
    Xz,
    Bz2,
    Lz4,
    #[value(name = "7z")]
    SevenZ,
    Mp4,
    Mov,
    Mkv,
    Webm,
    #[value(name = "3gp")]
    ThreeGp,
    #[value(name = "3g2")]
    ThreeG2,
    M4v,
    Ttf,
    Otf,
    Woff,
    Woff2,
    Stl,
    Obj,
    Ply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliPageSize {
    Original,
    A4,
    Letter,
}

impl From<CliPageSize> for iqleb_core::PdfPageSize {
    fn from(value: CliPageSize) -> Self {
        match value {
            CliPageSize::Original => Self::Original,
            CliPageSize::A4 => Self::A4,
            CliPageSize::Letter => Self::Letter,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliOrientation {
    Auto,
    Portrait,
    Landscape,
}

impl From<CliOrientation> for iqleb_core::PdfOrientation {
    fn from(value: CliOrientation) -> Self {
        match value {
            CliOrientation::Auto => Self::Auto,
            CliOrientation::Portrait => Self::Portrait,
            CliOrientation::Landscape => Self::Landscape,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliSvgPdf {
    Vector,
    Image,
}

impl From<CliSvgPdf> for iqleb_core::SvgPdfRoute {
    fn from(value: CliSvgPdf) -> Self {
        match value {
            CliSvgPdf::Vector => Self::Vector,
            CliSvgPdf::Image => Self::Image,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliAuEncoding {
    Pcm,
    #[value(alias = "ulaw")]
    Mulaw,
    Alaw,
}

impl From<CliAuEncoding> for iqleb_core::audio::AuEncoding {
    fn from(value: CliAuEncoding) -> Self {
        match value {
            CliAuEncoding::Pcm => Self::Pcm,
            CliAuEncoding::Mulaw => Self::MuLaw,
            CliAuEncoding::Alaw => Self::ALaw,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliAudioQuality {
    Small,
    Balanced,
    High,
}

impl From<CliAudioQuality> for iqleb_core::audio::QualityPreset {
    fn from(value: CliAudioQuality) -> Self {
        match value {
            CliAudioQuality::Small => Self::Small,
            CliAudioQuality::Balanced => Self::Balanced,
            CliAudioQuality::High => Self::High,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OutputCompression {
    None,
    Gzip,
    Zstd,
    Bzip2,
    Xz,
    Lzma,
}

impl OutputCompression {
    pub fn is_compressed(self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn suffix(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Gzip => Some("gz"),
            Self::Zstd => Some("zst"),
            Self::Bzip2 => Some("bz2"),
            Self::Xz => Some("xz"),
            Self::Lzma => Some("lzma"),
        }
    }
}

impl std::fmt::Display for OutputCompression {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::None => "none",
            Self::Gzip => "gzip",
            Self::Zstd => "zstd",
            Self::Bzip2 => "bzip2",
            Self::Xz => "xz",
            Self::Lzma => "lzma",
        };
        f.write_str(name)
    }
}

impl From<OutputCompression> for iqleb_core::Compression {
    fn from(value: OutputCompression) -> Self {
        match value {
            OutputCompression::None => Self::None,
            OutputCompression::Gzip => Self::Gzip,
            OutputCompression::Zstd => Self::Zstd,
            OutputCompression::Bzip2 => Self::Bzip2,
            OutputCompression::Xz => Self::Xz,
            OutputCompression::Lzma => Self::Lzma,
        }
    }
}

impl From<TargetFormat> for OutputFormat {
    fn from(value: TargetFormat) -> Self {
        match value {
            TargetFormat::Parquet => OutputFormat::Parquet,
            TargetFormat::Arrow => OutputFormat::Arrow,
            TargetFormat::Csv => OutputFormat::Csv,
            TargetFormat::Tsv => OutputFormat::Tsv,
            TargetFormat::Psv => OutputFormat::Psv,
            TargetFormat::DelimitedText => OutputFormat::DelimitedText,
            TargetFormat::Json => OutputFormat::Json,
            TargetFormat::Jsonl => OutputFormat::Jsonl,
            TargetFormat::Msgpack => OutputFormat::Msgpack,
            TargetFormat::Bson => OutputFormat::Bson,
            TargetFormat::Cbor => OutputFormat::Cbor,
            TargetFormat::Xlsx => OutputFormat::Xlsx,
            TargetFormat::Ods => OutputFormat::Ods,
            TargetFormat::Geojson => OutputFormat::Geojson,
            TargetFormat::Gpx => OutputFormat::Gpx,
            TargetFormat::Kml => OutputFormat::Kml,
            TargetFormat::Kmz => OutputFormat::Kmz,
            TargetFormat::Docx => OutputFormat::Docx,
            TargetFormat::Markdown => OutputFormat::Markdown,
            TargetFormat::PlainText => OutputFormat::PlainText,
            TargetFormat::Html => OutputFormat::Html,
            TargetFormat::Epub => OutputFormat::Epub,
            TargetFormat::Pptx => OutputFormat::Pptx,
            TargetFormat::Odt => OutputFormat::Odt,
            TargetFormat::Png => OutputFormat::Png,
            TargetFormat::Jpeg => OutputFormat::Jpeg,
            TargetFormat::Bmp => OutputFormat::Bmp,
            TargetFormat::Tiff => OutputFormat::Tiff,
            TargetFormat::Webp => OutputFormat::Webp,
            TargetFormat::Gif => OutputFormat::Gif,
            TargetFormat::Tga => OutputFormat::Tga,
            TargetFormat::Pnm => OutputFormat::Pnm,
            TargetFormat::Qoi => OutputFormat::Qoi,
            TargetFormat::Ico => OutputFormat::Ico,
            TargetFormat::Icns => OutputFormat::Icns,
            TargetFormat::Pdf => OutputFormat::Pdf,
            TargetFormat::Wav => OutputFormat::Wav,
            TargetFormat::Aiff => OutputFormat::Aiff,
            TargetFormat::Flac => OutputFormat::Flac,
            TargetFormat::M4a => OutputFormat::M4a,
            TargetFormat::Caf => OutputFormat::Caf,
            TargetFormat::Au => OutputFormat::Au,
            TargetFormat::Srt => OutputFormat::Srt,
            TargetFormat::Vtt => OutputFormat::Vtt,
            TargetFormat::Ass => OutputFormat::Ass,
            TargetFormat::Ssa => OutputFormat::Ssa,
            TargetFormat::Ttml => OutputFormat::Ttml,
            TargetFormat::Sbv => OutputFormat::Sbv,
            TargetFormat::MicroDvd => OutputFormat::MicroDvd,
            TargetFormat::Lrc => OutputFormat::Lrc,
            TargetFormat::Zip => OutputFormat::Zip,
            TargetFormat::Tar => OutputFormat::Tar,
            TargetFormat::TarGz => OutputFormat::TarGz,
            TargetFormat::TarZst => OutputFormat::TarZst,
            TargetFormat::TarXz => OutputFormat::TarXz,
            TargetFormat::TarBz2 => OutputFormat::TarBz2,
            TargetFormat::Gz => OutputFormat::Gz,
            TargetFormat::Zst => OutputFormat::Zst,
            TargetFormat::Xz => OutputFormat::Xz,
            TargetFormat::Bz2 => OutputFormat::Bz2,
            TargetFormat::Lz4 => OutputFormat::Lz4,
            TargetFormat::SevenZ => OutputFormat::SevenZ,
            TargetFormat::Mp4 => OutputFormat::Mp4,
            TargetFormat::Mov => OutputFormat::Mov,
            TargetFormat::Mkv => OutputFormat::Mkv,
            TargetFormat::Webm => OutputFormat::Webm,
            TargetFormat::ThreeGp => OutputFormat::ThreeGp,
            TargetFormat::ThreeG2 => OutputFormat::ThreeG2,
            TargetFormat::M4v => OutputFormat::M4v,
            TargetFormat::Ttf => OutputFormat::Ttf,
            TargetFormat::Otf => OutputFormat::Otf,
            TargetFormat::Woff => OutputFormat::Woff,
            TargetFormat::Woff2 => OutputFormat::Woff2,
            TargetFormat::Stl => OutputFormat::Stl,
            TargetFormat::Obj => OutputFormat::Obj,
            TargetFormat::Ply => OutputFormat::Ply,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliInputEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    Gbk,
    Big5,
    CodePage(iqleb_core::CodePage),
}

static INPUT_ENCODINGS: [CliInputEncoding; 28] = [
    CliInputEncoding::Utf8,
    CliInputEncoding::Utf16Le,
    CliInputEncoding::Utf16Be,
    CliInputEncoding::Windows1252,
    CliInputEncoding::Gbk,
    CliInputEncoding::Big5,
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp437),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp720),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp737),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp850),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp852),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp857),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp860),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp861),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp862),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp863),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp864),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp865),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Cp866),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows874),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows1250),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows1251),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows1253),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows1254),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows1255),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows1256),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Windows1257),
    CliInputEncoding::CodePage(iqleb_core::CodePage::Iso8859_6),
];

impl ValueEnum for CliInputEncoding {
    fn value_variants<'a>() -> &'a [Self] {
        &INPUT_ENCODINGS
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        Some(clap::builder::PossibleValue::new(
            iqleb_core::InputEncoding::from(*self).tag(),
        ))
    }
}

impl From<CliInputEncoding> for iqleb_core::InputEncoding {
    fn from(value: CliInputEncoding) -> Self {
        match value {
            CliInputEncoding::Utf8 => iqleb_core::InputEncoding::Utf8,
            CliInputEncoding::Utf16Le => iqleb_core::InputEncoding::Utf16Le,
            CliInputEncoding::Utf16Be => iqleb_core::InputEncoding::Utf16Be,
            CliInputEncoding::Windows1252 => iqleb_core::InputEncoding::Windows1252,
            CliInputEncoding::Gbk => iqleb_core::InputEncoding::Gbk,
            CliInputEncoding::Big5 => iqleb_core::InputEncoding::Big5,
            CliInputEncoding::CodePage(page) => iqleb_core::InputEncoding::CodePage(page),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliLineEnding {
    Lf,
    Crlf,
}

impl From<CliLineEnding> for iqleb_core::LineEnding {
    fn from(value: CliLineEnding) -> Self {
        match value {
            CliLineEnding::Lf => iqleb_core::LineEnding::Lf,
            CliLineEnding::Crlf => iqleb_core::LineEnding::Crlf,
        }
    }
}
