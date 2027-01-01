# Matrix route coverage

Every route in `core-formats/src/matrix.rs` should have a test that converts
it through `iqleb_core::convert` and checks the result. This page records how
that was measured and how the round-trip tests that close the gaps compare
their output.

## Measuring which routes a test converts

The repository has no tool for this. The measurement of 2026-11-26 used a
local patch of `convert_with` in `core/src/convert/entry.rs` that is not in the
repository. Whenever the environment variable `IQLEB_PAIR_TRACE` named a
directory, the patch appended one record per conversion to a file there:

- the refined input format and the target;
- whether the conversion succeeded;
- the test binary and the test name (the libtest thread name).

`cargo test --workspace --locked --no-fail-fast` then ran five times. A route
counted as covered when at least one test converted it successfully. The
result was 331 of 673 routes, and the five runs recorded the same set.

This figure is the baseline from before the round-trip tests below were added.
It does not count the coverage that those tests add.

Two points matter when the measurement is repeated:

- Routes reached only through `convert_to_writer` (standard output) are not
  seen, because that entry point does not go through `convert_with`.
- `std::env::args` panics on an argument that is not UTF-8. A trace that
  records the command-line arguments must use `std::env::args_os`, or the
  command-line tests that pass such names fail.

## Tabular round trips

`core/tests/matrix_round_trips/` builds one source per tabular input format,
converts it to every target `allowed_outputs` offers, converts each output
back to JSONL and compares the rows with the source's own JSONL conversion.
Before comparing, every cell is reduced to text so that targets that do not
keep types compare equal:

- An empty string and null are the same, because the delimited and
  spreadsheet writers cannot tell them apart and say so in a note.
- A number, or text that parses as one, compares as the shortest decimal of
  its `f64` value, so `3.50` read as text and `3.5` read as a number match.
- An RFC 3339 timestamp ending in `Z` compares without it, because the CSV
  reader stores a UTC timestamp without its zone and notes that it dropped
  the marker.
- A nested object or array compares as its compact JSON text, which is how
  the flat writers store it.

Some routes need a special source or check:

- A PDF target is only checked to start with `%PDF-`. A table drawn on a page
  does not read back as the same rows, and those routes have their own tests.
- The geodata sources hold points only. A GPX file reads back one table at a
  time, and lines land in its routes or tracks table, not in the default
  waypoints table.
- A shapefile source carries a WGS 84 `.prj`, because GeoJSON, GPX and KML
  refuse a layer whose coordinate system is undefined.
- Fixed-width text to delimited text has its own tests in `records.rs`. A
  `.fwf` file converts. A `.txt` file read with fixed widths refuses that
  target, because a `.txt` input offers no delimited-text output.

## The same content in another spelling

`core/tests/matrix_round_trips/spellings.rs` takes one text for each text
reader and converts it as UTF-8, UTF-8 with a byte order mark, UTF-16LE and
UTF-16BE (both marked), each with LF and with CRLF line ends. The output bytes,
the notes and the document report must equal those of the unmarked UTF-8 file
with LF. In UTF-16, an XML declaration that names UTF-8 names UTF-16 instead.

An exception belongs to a format and an encoding, never to one file. The test
requires each of these to be refused, so an exception that no longer holds turns
it red:

| Formats | Encodings refused | Reason |
| --- | --- | --- |
| JSON, JSONL, GeoJSON, Jupyter notebook | UTF-16 | JSON is read as UTF-8 only |
| Markdown, AsciiDoc, reStructuredText | UTF-16 | Markup is read as UTF-8 only |
| XML records, GPX, KML, SVG, flat ODP | UTF-16 | These XML readers take UTF-8 only |
| EML, MBOX | UTF-16 | Mail headers are ASCII-compatible bytes |
| ASCII STL, OBJ | UTF-16 | Text models are ASCII-compatible bytes; a UTF-16 STL is taken for a binary one and refused for its size |
| RTF, ASCII PLY, plain PNM | UTF-16, and UTF-8 with a mark | The file must start with its ASCII signature |

The contact, calendar and mail texts must be valid UTF-8 as a whole. A fixture
that folds a line inside a character, as the Apple and Google ones do, cannot
be written as UTF-16.
