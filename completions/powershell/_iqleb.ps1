
using namespace System.Management.Automation
using namespace System.Management.Automation.Language

Register-ArgumentCompleter -Native -CommandName 'iqleb' -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)

    $commandElements = $commandAst.CommandElements
    $command = @(
        'iqleb'
        for ($i = 1; $i -lt $commandElements.Count; $i++) {
            $element = $commandElements[$i]
            if ($element -isnot [StringConstantExpressionAst] -or
                $element.StringConstantType -ne [StringConstantType]::BareWord -or
                $element.Value.StartsWith('-') -or
                $element.Value -eq $wordToComplete) {
                break
        }
        $element.Value
    }) -join ';'

    $completions = @(switch ($command) {
        'iqleb' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('-V', '-V ', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('--version', '--version', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('convert', 'convert', [CompletionResultType]::ParameterValue, 'Convert one or more files to another format (each written next to its input unless -o/--output-dir is given)')
            [CompletionResult]::new('inspect', 'inspect', [CompletionResultType]::ParameterValue, 'Print a file''s schema, row count, per-column statistics and a small sample — or a bounded semantic PDF/DOCX/Markdown report — without modifying it')
            [CompletionResult]::new('formats', 'formats', [CompletionResultType]::ParameterValue, 'List supported input formats, accepted extensions and conversion targets')
            [CompletionResult]::new('addons', 'addons', [CompletionResultType]::ParameterValue, 'List, enable and remove add-ons: separate programs you install yourself that convert formats Iqleb does not convert itself')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'iqleb;convert' {
            [CompletionResult]::new('-o', '-o', [CompletionResultType]::ParameterName, 'Output file path; only valid with a single input. A CSV, TSV, PSV, delimited text, JSON or JSONL path ending in .gz, .zst, .zstd, .bz2, .xz or .lzma is compressed with that codec (defaults to the input''s new extension)')
            [CompletionResult]::new('--output', '--output', [CompletionResultType]::ParameterName, 'Output file path; only valid with a single input. A CSV, TSV, PSV, delimited text, JSON or JSONL path ending in .gz, .zst, .zstd, .bz2, .xz or .lzma is compressed with that codec (defaults to the input''s new extension)')
            [CompletionResult]::new('--output-compression', '--output-compression', [CompletionResultType]::ParameterName, 'Compression for CSV, TSV, PSV, delimited text, JSON and JSONL outputs: none, gzip, zstd, bzip2, xz or lzma. The canonical suffix is appended to each destination')
            [CompletionResult]::new('--output-dir', '--output-dir', [CompletionResultType]::ParameterName, 'Write every output into this directory instead of beside its input, keeping each input''s file stem; mutually exclusive with -o/--output')
            [CompletionResult]::new('--source-root', '--source-root', [CompletionResultType]::ParameterName, 'Keep folder structure: write each output under --output-dir at its input''s path relative to this one source root. Every input must lie inside the root; run one root at a time. Requires --output-dir')
            [CompletionResult]::new('--to', '--to', [CompletionResultType]::ParameterName, 'Target format; defaults to parquet for tabular inputs, csv for parquet inputs, png for images, markdown for DOCX, and docx for PDF/Markdown documents. Images also convert to pdf. Accepts ndjson for jsonl, feather for arrow, and md for markdown. Plain text is never a default: name `plain-text` or a .txt output. Default output filenames use canonical extensions (.jsonl, .arrow)')
            [CompletionResult]::new('--codec', '--codec', [CompletionResultType]::ParameterName, 'Parquet compression codec: snappy, zstd, zstd:<1-22>, gzip, lz4 or none')
            [CompletionResult]::new('--row-group-size', '--row-group-size', [CompletionResultType]::ParameterName, 'Parquet row-group size (1,024 – 10,000,000)')
            [CompletionResult]::new('--sheet', '--sheet', [CompletionResultType]::ParameterName, '--sheet, --table, --record, --page and --message are one option under five spellings: the workbook sheet, SQLite table, or image frame/TIFF page to read: name, zero-based index, or ''all'' for one output per sheet/table/frame/page (report-Sheet1.parquet, app-users.parquet, anim-1.png, …). ''all'' is reserved (fan-out) in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An XML file''s record element is named with --record (as --table); without it the root''s children must all be the same element. A mailbox (.mbox) has one message per output: --message all writes mailbox-0001.md, mailbox-0002.md, … and --message takes a name such as 0002 (the second message) or a zero-based index such as 1. An image''s frames/pages are numbered, so --page takes a number or ''all'', never a name. A PDF''s tables are selected for CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS output: --table p1-t1 is the first table on page 1. Any other input (CSV, JSON, Parquet, DOCX, Markdown, ...), and a PDF converted to any other format, has nothing to select, so a selector is refused for it before anything is converted; in a batch only that input fails')
            [CompletionResult]::new('--table', '--table', [CompletionResultType]::ParameterName, '--sheet, --table, --record, --page and --message are one option under five spellings: the workbook sheet, SQLite table, or image frame/TIFF page to read: name, zero-based index, or ''all'' for one output per sheet/table/frame/page (report-Sheet1.parquet, app-users.parquet, anim-1.png, …). ''all'' is reserved (fan-out) in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An XML file''s record element is named with --record (as --table); without it the root''s children must all be the same element. A mailbox (.mbox) has one message per output: --message all writes mailbox-0001.md, mailbox-0002.md, … and --message takes a name such as 0002 (the second message) or a zero-based index such as 1. An image''s frames/pages are numbered, so --page takes a number or ''all'', never a name. A PDF''s tables are selected for CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS output: --table p1-t1 is the first table on page 1. Any other input (CSV, JSON, Parquet, DOCX, Markdown, ...), and a PDF converted to any other format, has nothing to select, so a selector is refused for it before anything is converted; in a batch only that input fails')
            [CompletionResult]::new('--record', '--record', [CompletionResultType]::ParameterName, '--sheet, --table, --record, --page and --message are one option under five spellings: the workbook sheet, SQLite table, or image frame/TIFF page to read: name, zero-based index, or ''all'' for one output per sheet/table/frame/page (report-Sheet1.parquet, app-users.parquet, anim-1.png, …). ''all'' is reserved (fan-out) in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An XML file''s record element is named with --record (as --table); without it the root''s children must all be the same element. A mailbox (.mbox) has one message per output: --message all writes mailbox-0001.md, mailbox-0002.md, … and --message takes a name such as 0002 (the second message) or a zero-based index such as 1. An image''s frames/pages are numbered, so --page takes a number or ''all'', never a name. A PDF''s tables are selected for CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS output: --table p1-t1 is the first table on page 1. Any other input (CSV, JSON, Parquet, DOCX, Markdown, ...), and a PDF converted to any other format, has nothing to select, so a selector is refused for it before anything is converted; in a batch only that input fails')
            [CompletionResult]::new('--page', '--page', [CompletionResultType]::ParameterName, '--sheet, --table, --record, --page and --message are one option under five spellings: the workbook sheet, SQLite table, or image frame/TIFF page to read: name, zero-based index, or ''all'' for one output per sheet/table/frame/page (report-Sheet1.parquet, app-users.parquet, anim-1.png, …). ''all'' is reserved (fan-out) in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An XML file''s record element is named with --record (as --table); without it the root''s children must all be the same element. A mailbox (.mbox) has one message per output: --message all writes mailbox-0001.md, mailbox-0002.md, … and --message takes a name such as 0002 (the second message) or a zero-based index such as 1. An image''s frames/pages are numbered, so --page takes a number or ''all'', never a name. A PDF''s tables are selected for CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS output: --table p1-t1 is the first table on page 1. Any other input (CSV, JSON, Parquet, DOCX, Markdown, ...), and a PDF converted to any other format, has nothing to select, so a selector is refused for it before anything is converted; in a batch only that input fails')
            [CompletionResult]::new('--message', '--message', [CompletionResultType]::ParameterName, '--sheet, --table, --record, --page and --message are one option under five spellings: the workbook sheet, SQLite table, or image frame/TIFF page to read: name, zero-based index, or ''all'' for one output per sheet/table/frame/page (report-Sheet1.parquet, app-users.parquet, anim-1.png, …). ''all'' is reserved (fan-out) in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An XML file''s record element is named with --record (as --table); without it the root''s children must all be the same element. A mailbox (.mbox) has one message per output: --message all writes mailbox-0001.md, mailbox-0002.md, … and --message takes a name such as 0002 (the second message) or a zero-based index such as 1. An image''s frames/pages are numbered, so --page takes a number or ''all'', never a name. A PDF''s tables are selected for CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS output: --table p1-t1 is the first table on page 1. Any other input (CSV, JSON, Parquet, DOCX, Markdown, ...), and a PDF converted to any other format, has nothing to select, so a selector is refused for it before anything is converted; in a batch only that input fails')
            [CompletionResult]::new('-j', '-j', [CompletionResultType]::ParameterName, 'Convert up to N files concurrently and use up to N Parquet row-group encoders per conversion (encoder count capped at four)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'Convert up to N files concurrently and use up to N Parquet row-group encoders per conversion (encoder count capped at four)')
            [CompletionResult]::new('--verify', '--verify', [CompletionResultType]::ParameterName, 'After writing, re-read the output and confirm its row and column counts match what Iqleb read from the input. The check cannot show content that Iqleb did not read, which the conversion notes report when Iqleb knows of it. `--verify=values` also compares every value, null and column type of a Parquet or Arrow IPC output, and every row of a table split over Excel sheets, before it is published; other targets are refused. Image and tabular inputs are verified; a document input is refused before anything is converted')
            [CompletionResult]::new('--delimiter', '--delimiter', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: field delimiter to use instead of the extension''s comma, tab or pipe, or the .txt sniff (e.g. '';'' or ''\t'')')
            [CompletionResult]::new('--quote', '--quote', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: quote character to use instead of double quote (for example, a single quote)')
            [CompletionResult]::new('--escape', '--escape', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: escape character, used only inside quoted fields, where it is dropped and the next character kept as is (for example, a backslash: "C:\temp\new" reads as C:tempnew)')
            [CompletionResult]::new('--comment', '--comment', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: ignore records that begin with this comment marker (e.g. ''#'')')
            [CompletionResult]::new('--column-type', '--column-type', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: read column NAME as TYPE (text, int64, float64, boolean, date32 or timestamp; any letter case) instead of inferring it. Repeatable. NAME is everything before the last ''=''; overrides --schema-file and --all-strings for that column. A value that does not fit keeps the whole column as the original text, with a note')
            [CompletionResult]::new('--schema-file', '--schema-file', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: read column types from a local UTF-8 JSON file of at most 1 MiB, {"version": 1, "columns": {"id": "text"}}; --column-type overrides it')
            [CompletionResult]::new('--fixed-widths', '--fixed-widths', [CompletionResultType]::ParameterName, 'TXT, DAT and FWF: read the file as fixed-width text with this column layout — widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23. Nothing is guessed. Widths count characters, padding spaces are trimmed from each field, and the first line is the header unless --no-header is given. Cells are text; --column-type declares types')
            [CompletionResult]::new('--input-encoding', '--input-encoding', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT/FWF, DBF, Shapefile, SAS transport, and captions (SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD, TTML): text encoding of the input — utf-8, utf-16le, utf-16be, windows-1252, gbk and big5 (not for DBF, Shapefile or SAS transport) or a single-byte code page (cp437, cp720, cp737, cp850, cp852, cp857, cp860-cp866, windows-874, windows-1250, windows-1251, windows-1253 to windows-1257, iso-8859-6). Without it, UTF-8 is read and a UTF-16 byte order mark is recognised; a byte order mark that contradicts the setting is refused. An uncompressed delimited, fixed-width, plain-text or caption file (not TTML) that is not UTF-8 is read as windows-1252 or windows-1256 when its bytes show which. A DBF table takes its code page from the language driver byte, and a Shapefile from its .cpg file first; one that Iqleb does not map is refused unless this is given. SAS transport text outside ASCII is refused unless this is given. UTF-16 never applies to DBF, Shapefile or SAS transport')
            [CompletionResult]::new('--output-delimiter', '--output-delimiter', [CompletionResultType]::ParameterName, 'Tabular delimited-text output: field delimiter to write (e.g. '';'' or ''\t'')')
            [CompletionResult]::new('--line-ending', '--line-ending', [CompletionResultType]::ParameterName, 'Tabular delimited output: line ending (lf or crlf)')
            [CompletionResult]::new('--output-line-ending', '--output-line-ending', [CompletionResultType]::ParameterName, 'Tabular delimited output: line ending (lf or crlf)')
            [CompletionResult]::new('--quality', '--quality', [CompletionResultType]::ParameterName, 'Images: JPEG quality, 1–100. Ignored by the lossless encoders and by every tabular target — the spreadsheet equivalent is --codec')
            [CompletionResult]::new('--png-preset', '--png-preset', [CompletionResultType]::ParameterName, 'Images: PNG encoding effort preset (default, fast, best). Omitting it writes the same bytes as fast; default is a different, usually smaller encoding, and best is the smallest and slowest. Ignored by other image formats and tabular targets')
            [CompletionResult]::new('--max-size', '--max-size', [CompletionResultType]::ParameterName, 'Images: write a JPEG of at most this size (bytes, or with a KB, MB, GB, KiB, MiB or GiB suffix), using the highest quality that fits. Never resizes or crops, and fails without writing when even quality 1 is too large. Incompatible with --quality and --lossless')
            [CompletionResult]::new('--svg-size', '--svg-size', [CompletionResultType]::ParameterName, 'SVG input: draw the picture at this size instead of its own, as a scale (2x, 1.5x; 0.125x to 64x) or a target width or height in pixels (800w, 600h). The renderer draws at the new scale and the recorded resolution follows it (2x records 192 dpi). Refused for any input that is not an SVG')
            [CompletionResult]::new('--dpi', '--dpi', [CompletionResultType]::ParameterName, 'Presentation (PPTX) to PNG or JPG: resolution of each slide image in pixels per inch of slide size, from 36 to 600 (default 96). A 13.33 by 7.5 inch slide is 1280 by 720 pixels at 96. Refused for any other input')
            [CompletionResult]::new('--flac-level', '--flac-level', [CompletionResultType]::ParameterName, 'FLAC output: compression level, 0 (fastest, largest) to 8 (slowest, smallest); the audio is identical at every level. FLAC to FLAC is converted only when this, --sample-rate or --channels is given. Ignored by every other target')
            [CompletionResult]::new('--sample-rate', '--sample-rate', [CompletionResultType]::ParameterName, 'Audio output: sample rate in Hz to write instead of the source''s, 1000 to 768000. Omitting it keeps the source rate; a changed rate is reported as a note. Setting it also allows output in the input''s own format, such as WAV to WAV. Ignored by every non-audio target')
            [CompletionResult]::new('--channels', '--channels', [CompletionResultType]::ParameterName, 'Audio output: number of channels to write instead of the source''s. Mono and stereo convert into each other; any other change is refused. Omitting it keeps the source layout; a change is reported as a note. Setting it also allows output in the input''s own format. Ignored by every non-audio target')
            [CompletionResult]::new('--audio-quality', '--audio-quality', [CompletionResultType]::ParameterName, 'Audio output: quality preset (small, balanced, high) for an encoder that declares presets. WAV, AIFF, FLAC, M4A, CAF and AU have none and refuse it. Ignored by every non-audio target')
            [CompletionResult]::new('--bitrate', '--bitrate', [CompletionResultType]::ParameterName, 'Audio output: bitrate in kbps for an encoder that declares a bitrate range. WAV, AIFF, FLAC, M4A, CAF and AU have none and refuse it. Ignored by every non-audio target')
            [CompletionResult]::new('--au-encoding', '--au-encoding', [CompletionResultType]::ParameterName, 'AU output: sample encoding. pcm (the default) keeps the source bit depth; mulaw and alaw write 16-bit G.711 telephony audio, which is lossy. Ignored by every other target')
            [CompletionResult]::new('--video-stream', '--video-stream', [CompletionResultType]::ParameterName, 'Video input: copy this stream as the video track instead of the first video stream. N counts every stream of the container from 0, as `inspect` lists them. Selecting is not editing: the packets are copied unchanged and every stream left out is listed in the report. Refused when stream N does not exist or is not a video stream, and for any input that is not a video')
            [CompletionResult]::new('--audio-stream', '--audio-stream', [CompletionResultType]::ParameterName, 'Video input: copy this stream as the audio track instead of the first audio stream. N counts every stream of the container from 0, as `inspect` lists them. Refused when stream N does not exist or is not an audio stream, and for any input that is not a video')
            [CompletionResult]::new('--frame-rate', '--frame-rate', [CompletionResultType]::ParameterName, 'MicroDVD input and output: the frame rate in frames per second, as a number (25, 23.976) or a fraction (24000/1001). MicroDVD times are frame numbers, so writing MicroDVD always needs it and reading needs it when the file has no first entry such as {1}{1}23.976 declaring the rate; a rate the file declares wins. Refused without it, never guessed, and ignored by every other conversion. Frame rates are not converted: cue times keep their milliseconds')
            [CompletionResult]::new('--archive-level', '--archive-level', [CompletionResultType]::ParameterName, 'Archive and compressed-file output: compression level; entry contents are identical at every level. ZIP, TAR.GZ, GZIP, XZ and 7z take 0 (stored or fastest, largest) to 9 (slowest, smallest), TAR.ZST and ZSTD take 1 to 19, TAR.BZ2 and BZIP2 take 1 to 9; TAR and LZ4 have no level. Archives of the same format are repacked only when this is given. Ignored by every other target')
            [CompletionResult]::new('--page-size', '--page-size', [CompletionResultType]::ParameterName, 'PDF output: page size — original (each page the image''s own size; A4 for a table), a4 or letter. A4 and Letter pages turn landscape for wide images and wide tables, and an image is scaled to fit and centred')
            [CompletionResult]::new('--margin', '--margin', [CompletionResultType]::ParameterName, 'PDF output: blank margin around each image or table, in millimetres (0–50; default 0)')
            [CompletionResult]::new('--orientation', '--orientation', [CompletionResultType]::ParameterName, 'PDF output of a table: page orientation — auto (landscape when the columns are wider than a portrait page; default), portrait or landscape. Images ignore it')
            [CompletionResult]::new('--split-rows', '--split-rows', [CompletionResultType]::ParameterName, 'Excel output: continue on the next sheet when a sheet is full, or after N data rows with --split-rows=N, repeating the header row. Without it a table above 1,048,575 data rows is refused')
            [CompletionResult]::new('--split-by', '--split-by', [CompletionResultType]::ParameterName, 'Excel output: write one sheet for each value of this column, named after the value. Takes a column name, or a zero-based index when no column has that name')
            [CompletionResult]::new('--svg-pdf', '--svg-pdf', [CompletionResultType]::ParameterName, 'PDF output from an SVG: vector (default; paths, gradients and clips stay sharp when enlarged) or image (the drawing as one picture per page)')
            [CompletionResult]::new('--from', '--from', [CompletionResultType]::ParameterName, 'Input format for stdin (''-''), which has no extension to sniff, or the token that reads file inputs as that format whatever their extension (needs -o or --output-dir; html-tables reads an HTML page''s tables). Supported input extensions: csv, tsv, psv, txt, json, jsonl, ndjson, msgpack, mpk, bson, cbor, xlsx, xlsm, xltx, xltm, xlam, xls, xlsb, ods, pdf, docx, md, markdown, rtf, rtfd, textclipping, html, htm, adoc, asciidoc, rst, epub, odt, fb2, ipynb, eml, mbox, parquet, avro, orc, arrow, feather, db, sqlite, sqlite3, vcf, vcard, ics, ical, icalendar, dbf, fwf, dta, xpt, xml, geojson, gpx, kml, kmz, shp, gpkg, png, jpg, jpeg, jfif, bmp, tif, tiff, webp, gif, tga, pbm, pgm, ppm, pnm, pam, qoi, ico, icns, wav, wave, aiff, aif, aifc, flac, mp3, ogg, oga, m4a, caf, au, snd, svg, psd, psb, dng, cr2, cr3, nef, nrw, pef, srw, mp4, mov, mkv, webm, 3gp, 3g2, m4v, ts, mts, m2ts, mpg, mpeg, vob, srt, vtt, ass, ssa, lrc, ttml, dfxp, sbv, sub, zip, tar, tgz, tzst, txz, tbz2, lz4, cab, iso, 7z, cbz, cb7, ttf, otf, woff, woff2, eot, ttc, otc, stl, obj, ply, pptx, ppsx, potx, pptm, ppsm, potm, odp, fodp.')
            [CompletionResult]::new('--fail-on-loss', '--fail-on-loss', [CompletionResultType]::ParameterName, 'Refuse a conversion that would lose fidelity (precision, null or empty-string distinctions, column types, transparency, colour profile) instead of finishing with a note. The refusal happens before anything is published, so an existing output survives. Cannot be combined with output to stdout')
            [CompletionResult]::new('--overwrite', '--overwrite', [CompletionResultType]::ParameterName, 'Replace an existing output file. Without this flag a conversion whose output already exists fails and leaves that file as it is. Conflicts with --skip-existing')
            [CompletionResult]::new('--skip-existing', '--skip-existing', [CompletionResultType]::ParameterName, 'Leave an existing output file alone and skip that conversion instead of failing')
            [CompletionResult]::new('--dry-run', '--dry-run', [CompletionResultType]::ParameterName, 'Print what would be converted, where each output would go, and which inputs would be skipped or refused, without writing anything or creating any folder; exits 1 if any input would be refused')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Emit one JSON summary object on stdout instead of a line per file (for scripts) — same idea as `inspect --json`')
            [CompletionResult]::new('--no-header', '--no-header', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: treat the first row as data, not a header (columns become column_1, …)')
            [CompletionResult]::new('--all-strings', '--all-strings', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: skip type inference and read every column as text')
            [CompletionResult]::new('--output-no-header', '--output-no-header', [CompletionResultType]::ParameterName, 'Tabular delimited output: omit the header row')
            [CompletionResult]::new('--lossless', '--lossless', [CompletionResultType]::ParameterName, 'Images: preserve decoded sample depth and channels. Rejects JPEG, GIF and unsupported layouts, including 16-bit BMP/WebP output')
            [CompletionResult]::new('--strip-metadata', '--strip-metadata', [CompletionResultType]::ParameterName, 'Images: drop EXIF — GPS coordinates, camera serial, capture time — from the output. Already the behaviour of every image conversion; pass it to state the requirement. Orientation is applied to the pixels either way, so nothing is saved rotated. The ICC colour profile is kept in PNG, JPEG, WebP and TIFF output. Videos: leave out the location, camera and device tags; titles and other descriptive tags stay. Documents: drop the same data from the JPEG, PNG and WebP pictures copied from the input')
            [CompletionResult]::new('--keep-partial', '--keep-partial', [CompletionResultType]::ParameterName, 'Presentation (PPTX) to PNG or JPG with --page all: keep the slide images already written when a later slide fails or the run is cancelled, and write the slides whose names are free when another slide image already exists. Without it a run that fails leaves none of its images behind. Files that existed before the run are never removed')
            [CompletionResult]::new('--no-repeat-header', '--no-repeat-header', [CompletionResultType]::ParameterName, 'PDF output of a table: print the header row on the first page of each column band only, not on every page. Images ignore it')
            [CompletionResult]::new('--split-sheets', '--split-sheets', [CompletionResultType]::ParameterName, 'PDF output with --sheet all: write one PDF per sheet, table or frame instead of one PDF with every sheet in order, each under its name')
            [CompletionResult]::new('--combine', '--combine', [CompletionResultType]::ParameterName, 'Put every input image into the one file named by -o: a PDF with one page per image (each TIFF page and, with --page all, each animation frame on its own page), in the order the inputs are given, or, for -o ending .ico or .icns, one icon holding every image, smallest first, each image already a size the icon allows')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;inspect' {
            [CompletionResult]::new('--sheet', '--sheet', [CompletionResultType]::ParameterName, 'Excel sheet — or SQLite table, as --table — to read, by name or zero-based index. ''all'' is reserved in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An image takes a frame number within range; any other input without sheets or tables (CSV, Parquet, PDF, DOCX, Markdown, ...) refuses it')
            [CompletionResult]::new('--table', '--table', [CompletionResultType]::ParameterName, 'Excel sheet — or SQLite table, as --table — to read, by name or zero-based index. ''all'' is reserved in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An image takes a frame number within range; any other input without sheets or tables (CSV, Parquet, PDF, DOCX, Markdown, ...) refuses it')
            [CompletionResult]::new('--record', '--record', [CompletionResultType]::ParameterName, 'Excel sheet — or SQLite table, as --table — to read, by name or zero-based index. ''all'' is reserved in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An image takes a frame number within range; any other input without sheets or tables (CSV, Parquet, PDF, DOCX, Markdown, ...) refuses it')
            [CompletionResult]::new('--message', '--message', [CompletionResultType]::ParameterName, 'Excel sheet — or SQLite table, as --table — to read, by name or zero-based index. ''all'' is reserved in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named ''all'' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An image takes a frame number within range; any other input without sheets or tables (CSV, Parquet, PDF, DOCX, Markdown, ...) refuses it')
            [CompletionResult]::new('--delimiter', '--delimiter', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: field delimiter to use instead of the extension''s comma, tab or pipe, or the .txt sniff (e.g. '';'' or ''\t'')')
            [CompletionResult]::new('--quote', '--quote', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: quote character to use instead of double quote (for example, a single quote)')
            [CompletionResult]::new('--escape', '--escape', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: escape character, used only inside quoted fields, where it is dropped and the next character kept as is (for example, a backslash: "C:\temp\new" reads as C:tempnew)')
            [CompletionResult]::new('--comment', '--comment', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: ignore records that begin with this comment marker (e.g. ''#'')')
            [CompletionResult]::new('--column-type', '--column-type', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: read column NAME as TYPE (text, int64, float64, boolean, date32 or timestamp; any letter case) instead of inferring it. Repeatable. NAME is everything before the last ''=''; overrides --schema-file and --all-strings for that column. A value that does not fit keeps the whole column as the original text, with a note')
            [CompletionResult]::new('--schema-file', '--schema-file', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: read column types from a local UTF-8 JSON file of at most 1 MiB, {"version": 1, "columns": {"id": "text"}}; --column-type overrides it')
            [CompletionResult]::new('--fixed-widths', '--fixed-widths', [CompletionResultType]::ParameterName, 'TXT, DAT and FWF: read the file as fixed-width text with this column layout — widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23. Nothing is guessed. Widths count characters, padding spaces are trimmed from each field, and the first line is the header unless --no-header is given. Cells are text; --column-type declares types')
            [CompletionResult]::new('--input-encoding', '--input-encoding', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT/FWF, DBF, Shapefile, SAS transport, and captions (SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD, TTML): text encoding of the input — utf-8, utf-16le, utf-16be, windows-1252, gbk and big5 (not for DBF, Shapefile or SAS transport) or a single-byte code page (cp437, cp720, cp737, cp850, cp852, cp857, cp860-cp866, windows-874, windows-1250, windows-1251, windows-1253 to windows-1257, iso-8859-6). Without it, UTF-8 is read and a UTF-16 byte order mark is recognised; a byte order mark that contradicts the setting is refused. An uncompressed delimited, fixed-width, plain-text or caption file (not TTML) that is not UTF-8 is read as windows-1252 or windows-1256 when its bytes show which. A DBF table takes its code page from the language driver byte, and a Shapefile from its .cpg file first; one that Iqleb does not map is refused unless this is given. SAS transport text outside ASCII is refused unless this is given. UTF-16 never applies to DBF, Shapefile or SAS transport')
            [CompletionResult]::new('--split-rows', '--split-rows', [CompletionResultType]::ParameterName, 'Also read the whole table and list the sheets that ''convert --to xlsx'' with the same option would write, with their names and row counts')
            [CompletionResult]::new('--split-by', '--split-by', [CompletionResultType]::ParameterName, 'Also read the whole table and list the sheets that ''convert --to xlsx --split-by'' would write for this column, with their names and row counts')
            [CompletionResult]::new('--structure', '--structure', [CompletionResultType]::ParameterName, 'Print only fixed words and counts for a problem report. Use with the input path alone')
            [CompletionResult]::new('--list-sheets', '--list-sheets', [CompletionResultType]::ParameterName, 'List sheet names (or SQLite table names) with zero-based indices without sampling rows or statistics')
            [CompletionResult]::new('--list-tables', '--list-tables', [CompletionResultType]::ParameterName, 'List sheet names (or SQLite table names) with zero-based indices without sampling rows or statistics')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Emit the inspection as a single JSON object on stdout (for scripts)')
            [CompletionResult]::new('--no-header', '--no-header', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: treat the first row as data, not a header')
            [CompletionResult]::new('--all-strings', '--all-strings', [CompletionResultType]::ParameterName, 'CSV/TSV/PSV/TXT: skip type inference and report every column as text')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;formats' {
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Emit the format catalog as a single JSON object on stdout (for scripts)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('on', 'on', [CompletionResultType]::ParameterValue, 'Let Iqleb use the add-ons that you enable')
            [CompletionResult]::new('off', 'off', [CompletionResultType]::ParameterValue, 'Use no add-on at all; Iqleb then reads no add-on file')
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'List the add-ons in the add-ons folder')
            [CompletionResult]::new('show', 'show', [CompletionResultType]::ParameterValue, 'Show everything an add-on says about itself')
            [CompletionResult]::new('enable', 'enable', [CompletionResultType]::ParameterValue, 'Show an add-on, ask for confirmation and enable it')
            [CompletionResult]::new('check', 'check', [CompletionResultType]::ParameterValue, 'Test an add-on you are writing, on your own sample files')
            [CompletionResult]::new('disable', 'disable', [CompletionResultType]::ParameterValue, 'Stop using an add-on and keep its files')
            [CompletionResult]::new('remove', 'remove', [CompletionResultType]::ParameterValue, 'Ask for confirmation, then disable an add-on and delete its folder')
            [CompletionResult]::new('prefer', 'prefer', [CompletionResultType]::ParameterValue, 'Choose the add-on for a conversion that several enabled add-ons can do')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'iqleb;addons;on' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;off' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;list' {
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Print the list as JSON')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;show' {
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Print it as JSON')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;enable' {
            [CompletionResult]::new('--program', '--program', [CompletionResultType]::ParameterName, 'The full path of the program the add-on uses, if it uses one')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;check' {
            [CompletionResult]::new('--samples', '--samples', [CompletionResultType]::ParameterName, 'A folder with at least one input file for every conversion it declares')
            [CompletionResult]::new('--program', '--program', [CompletionResultType]::ParameterName, 'The full path of the program the add-on uses, if it uses one')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Print the results as JSON')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;disable' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;remove' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;prefer' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'iqleb;addons;help' {
            [CompletionResult]::new('on', 'on', [CompletionResultType]::ParameterValue, 'Let Iqleb use the add-ons that you enable')
            [CompletionResult]::new('off', 'off', [CompletionResultType]::ParameterValue, 'Use no add-on at all; Iqleb then reads no add-on file')
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'List the add-ons in the add-ons folder')
            [CompletionResult]::new('show', 'show', [CompletionResultType]::ParameterValue, 'Show everything an add-on says about itself')
            [CompletionResult]::new('enable', 'enable', [CompletionResultType]::ParameterValue, 'Show an add-on, ask for confirmation and enable it')
            [CompletionResult]::new('check', 'check', [CompletionResultType]::ParameterValue, 'Test an add-on you are writing, on your own sample files')
            [CompletionResult]::new('disable', 'disable', [CompletionResultType]::ParameterValue, 'Stop using an add-on and keep its files')
            [CompletionResult]::new('remove', 'remove', [CompletionResultType]::ParameterValue, 'Ask for confirmation, then disable an add-on and delete its folder')
            [CompletionResult]::new('prefer', 'prefer', [CompletionResultType]::ParameterValue, 'Choose the add-on for a conversion that several enabled add-ons can do')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'iqleb;addons;help;on' {
            break
        }
        'iqleb;addons;help;off' {
            break
        }
        'iqleb;addons;help;list' {
            break
        }
        'iqleb;addons;help;show' {
            break
        }
        'iqleb;addons;help;enable' {
            break
        }
        'iqleb;addons;help;check' {
            break
        }
        'iqleb;addons;help;disable' {
            break
        }
        'iqleb;addons;help;remove' {
            break
        }
        'iqleb;addons;help;prefer' {
            break
        }
        'iqleb;addons;help;help' {
            break
        }
        'iqleb;help' {
            [CompletionResult]::new('convert', 'convert', [CompletionResultType]::ParameterValue, 'Convert one or more files to another format (each written next to its input unless -o/--output-dir is given)')
            [CompletionResult]::new('inspect', 'inspect', [CompletionResultType]::ParameterValue, 'Print a file''s schema, row count, per-column statistics and a small sample — or a bounded semantic PDF/DOCX/Markdown report — without modifying it')
            [CompletionResult]::new('formats', 'formats', [CompletionResultType]::ParameterValue, 'List supported input formats, accepted extensions and conversion targets')
            [CompletionResult]::new('addons', 'addons', [CompletionResultType]::ParameterValue, 'List, enable and remove add-ons: separate programs you install yourself that convert formats Iqleb does not convert itself')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'iqleb;help;convert' {
            break
        }
        'iqleb;help;inspect' {
            break
        }
        'iqleb;help;formats' {
            break
        }
        'iqleb;help;addons' {
            [CompletionResult]::new('on', 'on', [CompletionResultType]::ParameterValue, 'Let Iqleb use the add-ons that you enable')
            [CompletionResult]::new('off', 'off', [CompletionResultType]::ParameterValue, 'Use no add-on at all; Iqleb then reads no add-on file')
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'List the add-ons in the add-ons folder')
            [CompletionResult]::new('show', 'show', [CompletionResultType]::ParameterValue, 'Show everything an add-on says about itself')
            [CompletionResult]::new('enable', 'enable', [CompletionResultType]::ParameterValue, 'Show an add-on, ask for confirmation and enable it')
            [CompletionResult]::new('check', 'check', [CompletionResultType]::ParameterValue, 'Test an add-on you are writing, on your own sample files')
            [CompletionResult]::new('disable', 'disable', [CompletionResultType]::ParameterValue, 'Stop using an add-on and keep its files')
            [CompletionResult]::new('remove', 'remove', [CompletionResultType]::ParameterValue, 'Ask for confirmation, then disable an add-on and delete its folder')
            [CompletionResult]::new('prefer', 'prefer', [CompletionResultType]::ParameterValue, 'Choose the add-on for a conversion that several enabled add-ons can do')
            break
        }
        'iqleb;help;addons;on' {
            break
        }
        'iqleb;help;addons;off' {
            break
        }
        'iqleb;help;addons;list' {
            break
        }
        'iqleb;help;addons;show' {
            break
        }
        'iqleb;help;addons;enable' {
            break
        }
        'iqleb;help;addons;check' {
            break
        }
        'iqleb;help;addons;disable' {
            break
        }
        'iqleb;help;addons;remove' {
            break
        }
        'iqleb;help;addons;prefer' {
            break
        }
        'iqleb;help;help' {
            break
        }
    })

    $completions.Where{ $_.CompletionText -like "$wordToComplete*" } |
        Sort-Object -Property ListItemText
}
