# Large files: memory and the `needs-memory` error

These pages explain which formats Iqleb streams in constant memory, which it must hold whole, and what to do when a file is too big to convert safely.

Iqleb converts files; it never edits data, runs transforms or touches the network. That shapes how it handles size.

If a file was refused, start with [Working around it](large-files/5-size-reads-pdf-and-workarounds.md#working-around-it). The other sections describe how files are read, the limits and how they are applied.

## Sections

- [Streaming vs whole-file formats](large-files/1-streaming-and-parallel-reading.md#streaming-vs-whole-file-formats)
- [Intra-file parallel reading (CSV/TSV/PSV/TXT, JSONL/NDJSON)](large-files/1-streaming-and-parallel-reading.md#intra-file-parallel-reading-csvtsvpsvtxt-jsonlndjson)
- [Process resource admission](large-files/2-resource-admission-and-expansion-ceiling.md#process-resource-admission)
- [The expansion ceiling on compressed text](large-files/2-resource-admission-and-expansion-ceiling.md#the-expansion-ceiling-on-compressed-text)
- [The `.xls` and `.xlsb` per-cell charge](large-files/2-resource-admission-and-expansion-ceiling.md#the-xls-and-xlsb-per-cell-charge)
- [Admission of whole-sheet workbook reads](large-files/2-resource-admission-and-expansion-ceiling.md#admission-of-whole-sheet-workbook-reads)
- [The workbook cell ceiling](large-files/3-workbook-cell-ceiling.md#the-workbook-cell-ceiling)
- [Fan-out over many sheets](large-files/4-fan-out-stdin-and-image-ceilings.md#fan-out-over-many-sheets)
- [Staged standard input](large-files/4-fan-out-stdin-and-image-ceilings.md#staged-standard-input)
- [The image decode ceiling](large-files/4-fan-out-stdin-and-image-ceilings.md#the-image-decode-ceiling)
- [Wide-table heap caps in `large_smoke`](large-files/4-fan-out-stdin-and-image-ceilings.md#wide-table-heap-caps-in-large_smoke)
- [The image decoder limit](large-files/4-fan-out-stdin-and-image-ceilings.md#the-image-decoder-limit)
- [Charging a size read from a file](large-files/5-size-reads-pdf-and-workarounds.md#charging-a-size-read-from-a-file)
- [PDF resource dictionaries shared by many pages](large-files/5-size-reads-pdf-and-workarounds.md#pdf-resource-dictionaries-shared-by-many-pages)
- [Working around it](large-files/5-size-reads-pdf-and-workarounds.md#working-around-it)
