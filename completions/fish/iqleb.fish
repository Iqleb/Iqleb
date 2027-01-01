# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_iqleb_global_optspecs
    string join \n h/help V/version
end

function __fish_iqleb_needs_command
    # Figure out if the current invocation already has a command.
    set -l cmd (commandline -opc)
    set -e cmd[1]
    argparse -s (__fish_iqleb_global_optspecs) -- $cmd 2>/dev/null
    or return
    if set -q argv[1]
        # Also print the command, so this can be used to figure out what it is.
        echo $argv[1]
        return 1
    end
    return 0
end

function __fish_iqleb_using_subcommand
    set -l cmd (__fish_iqleb_needs_command)
    test -z "$cmd"
    and return 1
    contains -- $cmd[1] $argv
end

complete -c iqleb -n "__fish_iqleb_needs_command" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_needs_command" -s V -l version -d 'Print version'
complete -c iqleb -n "__fish_iqleb_needs_command" -f -a "convert" -d 'Convert one or more files to another format (each written next to its input unless -o/--output-dir is given)'
complete -c iqleb -n "__fish_iqleb_needs_command" -f -a "inspect" -d 'Print a file\'s schema, row count, per-column statistics and a small sample — or a bounded semantic PDF/DOCX/Markdown report — without modifying it'
complete -c iqleb -n "__fish_iqleb_needs_command" -f -a "formats" -d 'List supported input formats, accepted extensions and conversion targets'
complete -c iqleb -n "__fish_iqleb_needs_command" -f -a "addons" -d 'List, enable and remove add-ons: separate programs you install yourself that convert formats Iqleb does not convert itself'
complete -c iqleb -n "__fish_iqleb_needs_command" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -s o -l output -d 'Output file path; only valid with a single input. A CSV, TSV, PSV, delimited text, JSON or JSONL path ending in .gz, .zst, .zstd, .bz2, .xz or .lzma is compressed with that codec (defaults to the input\'s new extension)' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l output-compression -d 'Compression for CSV, TSV, PSV, delimited text, JSON and JSONL outputs: none, gzip, zstd, bzip2, xz or lzma. The canonical suffix is appended to each destination' -r -f -a "none\t''
gzip\t''
zstd\t''
bzip2\t''
xz\t''
lzma\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l output-dir -d 'Write every output into this directory instead of beside its input, keeping each input\'s file stem; mutually exclusive with -o/--output' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l source-root -d 'Keep folder structure: write each output under --output-dir at its input\'s path relative to this one source root. Every input must lie inside the root; run one root at a time. Requires --output-dir' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l to -d 'Target format; defaults to parquet for tabular inputs, csv for parquet inputs, png for images, markdown for DOCX, and docx for PDF/Markdown documents. Images also convert to pdf. Accepts ndjson for jsonl, feather for arrow, and md for markdown. Plain text is never a default: name `plain-text` or a .txt output. Default output filenames use canonical extensions (.jsonl, .arrow)' -r -f -a "parquet\t''
arrow\t''
csv\t''
tsv\t''
psv\t''
delimited-text\t''
json\t''
jsonl\t''
msgpack\t''
bson\t''
cbor\t''
xlsx\t''
ods\t''
geojson\t''
gpx\t''
kml\t''
kmz\t''
docx\t''
markdown\t''
plain-text\t''
html\t''
epub\t''
pptx\t''
odt\t''
png\t''
jpeg\t''
bmp\t''
tiff\t''
webp\t''
gif\t''
tga\t''
pnm\t''
qoi\t''
ico\t''
icns\t''
pdf\t''
wav\t''
aiff\t''
flac\t''
m4a\t''
caf\t''
au\t''
srt\t''
vtt\t''
ass\t''
ssa\t''
ttml\t''
sbv\t''
microdvd\t''
lrc\t''
zip\t''
tar\t''
tar.gz\t''
tar.zst\t''
tar.xz\t''
tar.bz2\t''
gz\t''
zst\t''
xz\t''
bz2\t''
lz4\t''
7z\t''
mp4\t''
mov\t''
mkv\t''
webm\t''
3gp\t''
3g2\t''
m4v\t''
ttf\t''
otf\t''
woff\t''
woff2\t''
stl\t''
obj\t''
ply\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l codec -d 'Parquet compression codec: snappy, zstd, zstd:<1-22>, gzip, lz4 or none' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l row-group-size -d 'Parquet row-group size (1,024 – 10,000,000)' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l sheet -l table -l record -l page -l message -d '--sheet, --table, --record, --page and --message are one option under five spellings: the workbook sheet, SQLite table, or image frame/TIFF page to read: name, zero-based index, or \'all\' for one output per sheet/table/frame/page (report-Sheet1.parquet, app-users.parquet, anim-1.png, …). \'all\' is reserved (fan-out) in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named \'all\' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An XML file\'s record element is named with --record (as --table); without it the root\'s children must all be the same element. A mailbox (.mbox) has one message per output: --message all writes mailbox-0001.md, mailbox-0002.md, … and --message takes a name such as 0002 (the second message) or a zero-based index such as 1. An image\'s frames/pages are numbered, so --page takes a number or \'all\', never a name. A PDF\'s tables are selected for CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS output: --table p1-t1 is the first table on page 1. Any other input (CSV, JSON, Parquet, DOCX, Markdown, ...), and a PDF converted to any other format, has nothing to select, so a selector is refused for it before anything is converted; in a batch only that input fails' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -s j -l jobs -d 'Convert up to N files concurrently and use up to N Parquet row-group encoders per conversion (encoder count capped at four)' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l verify -d 'After writing, re-read the output and confirm its row and column counts match what Iqleb read from the input. The check cannot show content that Iqleb did not read, which the conversion notes report when Iqleb knows of it. `--verify=values` also compares every value, null and column type of a Parquet or Arrow IPC output, and every row of a table split over Excel sheets, before it is published; other targets are refused. Image and tabular inputs are verified; a document input is refused before anything is converted' -r -f -a "counts\t''
values\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l delimiter -d 'CSV/TSV/PSV/TXT: field delimiter to use instead of the extension\'s comma, tab or pipe, or the .txt sniff (e.g. \';\' or \'\\t\')' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l quote -d 'CSV/TSV/PSV/TXT: quote character to use instead of double quote (for example, a single quote)' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l escape -d 'CSV/TSV/PSV/TXT: escape character, used only inside quoted fields, where it is dropped and the next character kept as is (for example, a backslash: "C:\\temp\\new" reads as C:tempnew)' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l comment -d 'CSV/TSV/PSV/TXT: ignore records that begin with this comment marker (e.g. \'#\')' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l column-type -d 'CSV/TSV/PSV/TXT: read column NAME as TYPE (text, int64, float64, boolean, date32 or timestamp; any letter case) instead of inferring it. Repeatable. NAME is everything before the last \'=\'; overrides --schema-file and --all-strings for that column. A value that does not fit keeps the whole column as the original text, with a note' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l schema-file -d 'CSV/TSV/PSV/TXT: read column types from a local UTF-8 JSON file of at most 1 MiB, {"version": 1, "columns": {"id": "text"}}; --column-type overrides it' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l fixed-widths -d 'TXT, DAT and FWF: read the file as fixed-width text with this column layout — widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23. Nothing is guessed. Widths count characters, padding spaces are trimmed from each field, and the first line is the header unless --no-header is given. Cells are text; --column-type declares types' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l input-encoding -d 'CSV/TSV/PSV/TXT/FWF, DBF, Shapefile, SAS transport, and captions (SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD, TTML): text encoding of the input — utf-8, utf-16le, utf-16be, windows-1252, gbk and big5 (not for DBF, Shapefile or SAS transport) or a single-byte code page (cp437, cp720, cp737, cp850, cp852, cp857, cp860-cp866, windows-874, windows-1250, windows-1251, windows-1253 to windows-1257, iso-8859-6). Without it, UTF-8 is read and a UTF-16 byte order mark is recognised; a byte order mark that contradicts the setting is refused. An uncompressed delimited, fixed-width, plain-text or caption file (not TTML) that is not UTF-8 is read as windows-1252 or windows-1256 when its bytes show which. A DBF table takes its code page from the language driver byte, and a Shapefile from its .cpg file first; one that Iqleb does not map is refused unless this is given. SAS transport text outside ASCII is refused unless this is given. UTF-16 never applies to DBF, Shapefile or SAS transport' -r -f -a "utf-8\t''
utf-16le\t''
utf-16be\t''
windows-1252\t''
gbk\t''
big5\t''
cp437\t''
cp720\t''
cp737\t''
cp850\t''
cp852\t''
cp857\t''
cp860\t''
cp861\t''
cp862\t''
cp863\t''
cp864\t''
cp865\t''
cp866\t''
windows-874\t''
windows-1250\t''
windows-1251\t''
windows-1253\t''
windows-1254\t''
windows-1255\t''
windows-1256\t''
windows-1257\t''
iso-8859-6\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l output-delimiter -d 'Tabular delimited-text output: field delimiter to write (e.g. \';\' or \'\\t\')' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l line-ending -l output-line-ending -d 'Tabular delimited output: line ending (lf or crlf)' -r -f -a "lf\t''
crlf\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l quality -d 'Images: JPEG quality, 1–100. Ignored by the lossless encoders and by every tabular target — the spreadsheet equivalent is --codec' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l png-preset -d 'Images: PNG encoding effort preset (default, fast, best). Omitting it writes the same bytes as fast; default is a different, usually smaller encoding, and best is the smallest and slowest. Ignored by other image formats and tabular targets' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l max-size -d 'Images: write a JPEG of at most this size (bytes, or with a KB, MB, GB, KiB, MiB or GiB suffix), using the highest quality that fits. Never resizes or crops, and fails without writing when even quality 1 is too large. Incompatible with --quality and --lossless' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l svg-size -d 'SVG input: draw the picture at this size instead of its own, as a scale (2x, 1.5x; 0.125x to 64x) or a target width or height in pixels (800w, 600h). The renderer draws at the new scale and the recorded resolution follows it (2x records 192 dpi). Refused for any input that is not an SVG' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l dpi -d 'Presentation (PPTX) to PNG or JPG: resolution of each slide image in pixels per inch of slide size, from 36 to 600 (default 96). A 13.33 by 7.5 inch slide is 1280 by 720 pixels at 96. Refused for any other input' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l flac-level -d 'FLAC output: compression level, 0 (fastest, largest) to 8 (slowest, smallest); the audio is identical at every level. FLAC to FLAC is converted only when this, --sample-rate or --channels is given. Ignored by every other target' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l sample-rate -d 'Audio output: sample rate in Hz to write instead of the source\'s, 1000 to 768000. Omitting it keeps the source rate; a changed rate is reported as a note. Setting it also allows output in the input\'s own format, such as WAV to WAV. Ignored by every non-audio target' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l channels -d 'Audio output: number of channels to write instead of the source\'s. Mono and stereo convert into each other; any other change is refused. Omitting it keeps the source layout; a change is reported as a note. Setting it also allows output in the input\'s own format. Ignored by every non-audio target' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l audio-quality -d 'Audio output: quality preset (small, balanced, high) for an encoder that declares presets. WAV, AIFF, FLAC, M4A, CAF and AU have none and refuse it. Ignored by every non-audio target' -r -f -a "small\t''
balanced\t''
high\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l bitrate -d 'Audio output: bitrate in kbps for an encoder that declares a bitrate range. WAV, AIFF, FLAC, M4A, CAF and AU have none and refuse it. Ignored by every non-audio target' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l au-encoding -d 'AU output: sample encoding. pcm (the default) keeps the source bit depth; mulaw and alaw write 16-bit G.711 telephony audio, which is lossy. Ignored by every other target' -r -f -a "pcm\t''
mulaw\t''
alaw\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l video-stream -d 'Video input: copy this stream as the video track instead of the first video stream. N counts every stream of the container from 0, as `inspect` lists them. Selecting is not editing: the packets are copied unchanged and every stream left out is listed in the report. Refused when stream N does not exist or is not a video stream, and for any input that is not a video' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l audio-stream -d 'Video input: copy this stream as the audio track instead of the first audio stream. N counts every stream of the container from 0, as `inspect` lists them. Refused when stream N does not exist or is not an audio stream, and for any input that is not a video' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l frame-rate -d 'MicroDVD input and output: the frame rate in frames per second, as a number (25, 23.976) or a fraction (24000/1001). MicroDVD times are frame numbers, so writing MicroDVD always needs it and reading needs it when the file has no first entry such as {1}{1}23.976 declaring the rate; a rate the file declares wins. Refused without it, never guessed, and ignored by every other conversion. Frame rates are not converted: cue times keep their milliseconds' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l archive-level -d 'Archive and compressed-file output: compression level; entry contents are identical at every level. ZIP, TAR.GZ, GZIP, XZ and 7z take 0 (stored or fastest, largest) to 9 (slowest, smallest), TAR.ZST and ZSTD take 1 to 19, TAR.BZ2 and BZIP2 take 1 to 9; TAR and LZ4 have no level. Archives of the same format are repacked only when this is given. Ignored by every other target' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l page-size -d 'PDF output: page size — original (each page the image\'s own size; A4 for a table), a4 or letter. A4 and Letter pages turn landscape for wide images and wide tables, and an image is scaled to fit and centred' -r -f -a "original\t''
a4\t''
letter\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l margin -d 'PDF output: blank margin around each image or table, in millimetres (0–50; default 0)' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l orientation -d 'PDF output of a table: page orientation — auto (landscape when the columns are wider than a portrait page; default), portrait or landscape. Images ignore it' -r -f -a "auto\t''
portrait\t''
landscape\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l split-rows -d 'Excel output: continue on the next sheet when a sheet is full, or after N data rows with --split-rows=N, repeating the header row. Without it a table above 1,048,575 data rows is refused' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l split-by -d 'Excel output: write one sheet for each value of this column, named after the value. Takes a column name, or a zero-based index when no column has that name' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l svg-pdf -d 'PDF output from an SVG: vector (default; paths, gradients and clips stay sharp when enlarged) or image (the drawing as one picture per page)' -r -f -a "vector\t''
image\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l from -d 'Input format for stdin (\'-\'), which has no extension to sniff, or the token that reads file inputs as that format whatever their extension (needs -o or --output-dir; html-tables reads an HTML page\'s tables). Supported input extensions: csv, tsv, psv, txt, json, jsonl, ndjson, msgpack, mpk, bson, cbor, xlsx, xlsm, xltx, xltm, xlam, xls, xlsb, ods, pdf, docx, md, markdown, rtf, rtfd, textclipping, html, htm, adoc, asciidoc, rst, epub, odt, fb2, ipynb, eml, mbox, parquet, avro, orc, arrow, feather, db, sqlite, sqlite3, vcf, vcard, ics, ical, icalendar, dbf, fwf, dta, xpt, xml, geojson, gpx, kml, kmz, shp, gpkg, png, jpg, jpeg, jfif, bmp, tif, tiff, webp, gif, tga, pbm, pgm, ppm, pnm, pam, qoi, ico, icns, wav, wave, aiff, aif, aifc, flac, mp3, ogg, oga, m4a, caf, au, snd, svg, psd, psb, dng, cr2, cr3, nef, nrw, pef, srw, mp4, mov, mkv, webm, 3gp, 3g2, m4v, ts, mts, m2ts, mpg, mpeg, vob, srt, vtt, ass, ssa, lrc, ttml, dfxp, sbv, sub, zip, tar, tgz, tzst, txz, tbz2, lz4, cab, iso, 7z, cbz, cb7, ttf, otf, woff, woff2, eot, ttc, otc, stl, obj, ply, pptx, ppsx, potx, pptm, ppsm, potm, odp, fodp.' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l fail-on-loss -d 'Refuse a conversion that would lose fidelity (precision, null or empty-string distinctions, column types, transparency, colour profile) instead of finishing with a note. The refusal happens before anything is published, so an existing output survives. Cannot be combined with output to stdout'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l overwrite -d 'Replace an existing output file. Without this flag a conversion whose output already exists fails and leaves that file as it is. Conflicts with --skip-existing'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l skip-existing -d 'Leave an existing output file alone and skip that conversion instead of failing'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l dry-run -d 'Print what would be converted, where each output would go, and which inputs would be skipped or refused, without writing anything or creating any folder; exits 1 if any input would be refused'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l json -d 'Emit one JSON summary object on stdout instead of a line per file (for scripts) — same idea as `inspect --json`'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l no-header -d 'CSV/TSV/PSV/TXT: treat the first row as data, not a header (columns become column_1, …)'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l all-strings -d 'CSV/TSV/PSV/TXT: skip type inference and read every column as text'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l output-no-header -d 'Tabular delimited output: omit the header row'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l lossless -d 'Images: preserve decoded sample depth and channels. Rejects JPEG, GIF and unsupported layouts, including 16-bit BMP/WebP output'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l strip-metadata -d 'Images: drop EXIF — GPS coordinates, camera serial, capture time — from the output. Already the behaviour of every image conversion; pass it to state the requirement. Orientation is applied to the pixels either way, so nothing is saved rotated. The ICC colour profile is kept in PNG, JPEG, WebP and TIFF output. Videos: leave out the location, camera and device tags; titles and other descriptive tags stay. Documents: drop the same data from the JPEG, PNG and WebP pictures copied from the input'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l keep-partial -d 'Presentation (PPTX) to PNG or JPG with --page all: keep the slide images already written when a later slide fails or the run is cancelled, and write the slides whose names are free when another slide image already exists. Without it a run that fails leaves none of its images behind. Files that existed before the run are never removed'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l no-repeat-header -d 'PDF output of a table: print the header row on the first page of each column band only, not on every page. Images ignore it'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l split-sheets -d 'PDF output with --sheet all: write one PDF per sheet, table or frame instead of one PDF with every sheet in order, each under its name'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -l combine -d 'Put every input image into the one file named by -o: a PDF with one page per image (each TIFF page and, with --page all, each animation frame on its own page), in the order the inputs are given, or, for -o ending .ico or .icns, one icon holding every image, smallest first, each image already a size the icon allows'
complete -c iqleb -n "__fish_iqleb_using_subcommand convert" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l sheet -l table -l record -l message -d 'Excel sheet — or SQLite table, as --table — to read, by name or zero-based index. \'all\' is reserved in any letter case unless a sheet or table has exactly that name (ALL, All), which then wins; a sheet literally named \'all\' is reached by index; a value made of digits is matched against the names first and otherwise used as a zero-based index. An image takes a frame number within range; any other input without sheets or tables (CSV, Parquet, PDF, DOCX, Markdown, ...) refuses it' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l delimiter -d 'CSV/TSV/PSV/TXT: field delimiter to use instead of the extension\'s comma, tab or pipe, or the .txt sniff (e.g. \';\' or \'\\t\')' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l quote -d 'CSV/TSV/PSV/TXT: quote character to use instead of double quote (for example, a single quote)' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l escape -d 'CSV/TSV/PSV/TXT: escape character, used only inside quoted fields, where it is dropped and the next character kept as is (for example, a backslash: "C:\\temp\\new" reads as C:tempnew)' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l comment -d 'CSV/TSV/PSV/TXT: ignore records that begin with this comment marker (e.g. \'#\')' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l column-type -d 'CSV/TSV/PSV/TXT: read column NAME as TYPE (text, int64, float64, boolean, date32 or timestamp; any letter case) instead of inferring it. Repeatable. NAME is everything before the last \'=\'; overrides --schema-file and --all-strings for that column. A value that does not fit keeps the whole column as the original text, with a note' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l schema-file -d 'CSV/TSV/PSV/TXT: read column types from a local UTF-8 JSON file of at most 1 MiB, {"version": 1, "columns": {"id": "text"}}; --column-type overrides it' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l fixed-widths -d 'TXT, DAT and FWF: read the file as fixed-width text with this column layout — widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23. Nothing is guessed. Widths count characters, padding spaces are trimmed from each field, and the first line is the header unless --no-header is given. Cells are text; --column-type declares types' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l input-encoding -d 'CSV/TSV/PSV/TXT/FWF, DBF, Shapefile, SAS transport, and captions (SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD, TTML): text encoding of the input — utf-8, utf-16le, utf-16be, windows-1252, gbk and big5 (not for DBF, Shapefile or SAS transport) or a single-byte code page (cp437, cp720, cp737, cp850, cp852, cp857, cp860-cp866, windows-874, windows-1250, windows-1251, windows-1253 to windows-1257, iso-8859-6). Without it, UTF-8 is read and a UTF-16 byte order mark is recognised; a byte order mark that contradicts the setting is refused. An uncompressed delimited, fixed-width, plain-text or caption file (not TTML) that is not UTF-8 is read as windows-1252 or windows-1256 when its bytes show which. A DBF table takes its code page from the language driver byte, and a Shapefile from its .cpg file first; one that Iqleb does not map is refused unless this is given. SAS transport text outside ASCII is refused unless this is given. UTF-16 never applies to DBF, Shapefile or SAS transport' -r -f -a "utf-8\t''
utf-16le\t''
utf-16be\t''
windows-1252\t''
gbk\t''
big5\t''
cp437\t''
cp720\t''
cp737\t''
cp850\t''
cp852\t''
cp857\t''
cp860\t''
cp861\t''
cp862\t''
cp863\t''
cp864\t''
cp865\t''
cp866\t''
windows-874\t''
windows-1250\t''
windows-1251\t''
windows-1253\t''
windows-1254\t''
windows-1255\t''
windows-1256\t''
windows-1257\t''
iso-8859-6\t''"
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l split-rows -d 'Also read the whole table and list the sheets that \'convert --to xlsx\' with the same option would write, with their names and row counts' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l split-by -d 'Also read the whole table and list the sheets that \'convert --to xlsx --split-by\' would write for this column, with their names and row counts' -r
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l structure -d 'Print only fixed words and counts for a problem report. Use with the input path alone'
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l list-sheets -l list-tables -d 'List sheet names (or SQLite table names) with zero-based indices without sampling rows or statistics'
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l json -d 'Emit the inspection as a single JSON object on stdout (for scripts)'
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l no-header -d 'CSV/TSV/PSV/TXT: treat the first row as data, not a header'
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -l all-strings -d 'CSV/TSV/PSV/TXT: skip type inference and report every column as text'
complete -c iqleb -n "__fish_iqleb_using_subcommand inspect" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand formats" -l json -d 'Emit the format catalog as a single JSON object on stdout (for scripts)'
complete -c iqleb -n "__fish_iqleb_using_subcommand formats" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "on" -d 'Let Iqleb use the add-ons that you enable'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "off" -d 'Use no add-on at all; Iqleb then reads no add-on file'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "list" -d 'List the add-ons in the add-ons folder'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "show" -d 'Show everything an add-on says about itself'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "enable" -d 'Show an add-on, ask for confirmation and enable it'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "check" -d 'Test an add-on you are writing, on your own sample files'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "disable" -d 'Stop using an add-on and keep its files'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "remove" -d 'Ask for confirmation, then disable an add-on and delete its folder'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "prefer" -d 'Choose the add-on for a conversion that several enabled add-ons can do'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and not __fish_seen_subcommand_from on off list show enable check disable remove prefer help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from on" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from off" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from list" -l json -d 'Print the list as JSON'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from list" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from show" -l json -d 'Print it as JSON'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from show" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from enable" -l program -d 'The full path of the program the add-on uses, if it uses one' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from enable" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from check" -l samples -d 'A folder with at least one input file for every conversion it declares' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from check" -l program -d 'The full path of the program the add-on uses, if it uses one' -r -F
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from check" -l json -d 'Print the results as JSON'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from check" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from disable" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from remove" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from prefer" -s h -l help -d 'Print help'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "on" -d 'Let Iqleb use the add-ons that you enable'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "off" -d 'Use no add-on at all; Iqleb then reads no add-on file'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "list" -d 'List the add-ons in the add-ons folder'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "show" -d 'Show everything an add-on says about itself'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "enable" -d 'Show an add-on, ask for confirmation and enable it'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "check" -d 'Test an add-on you are writing, on your own sample files'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "disable" -d 'Stop using an add-on and keep its files'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "remove" -d 'Ask for confirmation, then disable an add-on and delete its folder'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "prefer" -d 'Choose the add-on for a conversion that several enabled add-ons can do'
complete -c iqleb -n "__fish_iqleb_using_subcommand addons; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and not __fish_seen_subcommand_from convert inspect formats addons help" -f -a "convert" -d 'Convert one or more files to another format (each written next to its input unless -o/--output-dir is given)'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and not __fish_seen_subcommand_from convert inspect formats addons help" -f -a "inspect" -d 'Print a file\'s schema, row count, per-column statistics and a small sample — or a bounded semantic PDF/DOCX/Markdown report — without modifying it'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and not __fish_seen_subcommand_from convert inspect formats addons help" -f -a "formats" -d 'List supported input formats, accepted extensions and conversion targets'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and not __fish_seen_subcommand_from convert inspect formats addons help" -f -a "addons" -d 'List, enable and remove add-ons: separate programs you install yourself that convert formats Iqleb does not convert itself'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and not __fish_seen_subcommand_from convert inspect formats addons help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "on" -d 'Let Iqleb use the add-ons that you enable'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "off" -d 'Use no add-on at all; Iqleb then reads no add-on file'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "list" -d 'List the add-ons in the add-ons folder'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "show" -d 'Show everything an add-on says about itself'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "enable" -d 'Show an add-on, ask for confirmation and enable it'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "check" -d 'Test an add-on you are writing, on your own sample files'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "disable" -d 'Stop using an add-on and keep its files'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "remove" -d 'Ask for confirmation, then disable an add-on and delete its folder'
complete -c iqleb -n "__fish_iqleb_using_subcommand help; and __fish_seen_subcommand_from addons" -f -a "prefer" -d 'Choose the add-on for a conversion that several enabled add-ons can do'
