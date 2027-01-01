# PDF aggregate content-stream ceiling

`max_interpreted_content_bytes` is 128 MiB. It bounds the decoded content-stream
bytes that the PDF reader interprets across all pages, for `convert` and `inspect`
alike.

## What counts

- Every decoded byte of a page's content and of each form it paints counts,
  drawing operators included.
- A stream shared by many pages counts once for every page that interprets it,
  while being decoded only once.

The ceiling exists for pages that yield no blocks. The 30-second deadline, which
applies to `inspect` and to every PDF conversion, alone would let each such page cost
its whole stream every time. The 50,000-block limit of
[PDF to DOCX](08-pdf-what-is-enforced-now-and-what-remains-gated.md#pdf-to-docx) never
counts them.

A refusal is `limit-exceeded` at `pdf-budget`. It names the page that crossed the
ceiling, and says that drawing operators count and that a smaller file or fewer
pages converts.

A single stream is refused by its own per-stream bound before the aggregate is
consulted: the larger of 64 MiB and 500 times its compressed size, never more than
256 MiB.

## Why 128 MiB

The ceiling is sized from the slowest input, not the typical one. Measured on
4 CPUs in a release build:

- A page of nearly incompressible `x y l` operators interprets at about 15.6 MB/s.
- A page of 200,000 two-byte tokens interprets at about 11 MB/s. 200,000 is the
  per-page token limit, so this is the densest a page can be.

128 MiB of the densest content takes about 12 seconds, under half of the deadline.
256 MiB would take about 24 seconds. Memory does not grow with the ceiling: peak
resident size follows the file, which is held in memory, and the largest single
stream, not the decoded total. That is why the map-page rows grow with the page count.

| Input (release build, 4 CPUs) | Decoded total | Time | Peak RSS |
| --- | --- | --- | --- |
| 600 map pages of 56 KB (14 MB file) | 33.6 MB | 2.1 s | 31 MB |
| 1,200 map pages | 67 MB | 4.5 s | 45 MB |
| 2,400 map pages (ceiling not applied) | 134 MB | 8.6 s | 75 MB |
| 339 pages of 396,000 bytes at the token limit | 134 MB | 10.6 s | 17 MB |
| One page of 60 MiB of whitespace | 63 MB | 0.1 s | 73 MB |
