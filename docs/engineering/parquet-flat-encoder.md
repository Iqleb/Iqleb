# The flat-column Parquet encoder

This page describes how `core/src/write/parquet/flat/` encodes the columns of
flat tables without the `parquet` crate's column writers, and what keeps its
files identical to the crate's.

The crate hashes every value into a general hash table and copies each through
a list of positions. With the crate's writers, encoding is the largest cost of
CSV to Parquet.

## What it encodes

A table goes through the flat encoder when all of these hold:

- every column is nullable and is one of Int64, Float64, Date32, Timestamp in
  microseconds, Boolean or Utf8;
- the codec is Snappy, zstd or none;
- the writer settings keep dictionaries on.

The crate encodes any other table.

A column that turns out not to fit is encoded by the crate instead, from the
same batches:

- a Float64 column that holds a NaN;
- a number column whose dictionary reaches 1 MiB;
- in a table of more than 16 columns, where the settings replace the fallback
  encoding with PLAIN, a Boolean column and a text column whose dictionary
  reaches 1 MiB;
- a column whose pages do not fit the page budget, so that the refusal is the
  crate route's own.

## The files are the crate's, byte for byte

The encoder cuts pages, fills dictionaries, chooses encodings and writes
statistics at the same places as `parquet` 59.3.3, and the output of both is
identical. Page headers, column metadata and both page indexes come from the
crate's public writers and builders.

`core/src/write/parquet/tests/flat.rs` compares whole files with the crate's
own `ArrowWriter` over generated tables. If an upgrade of `parquet` changes the
bytes, those tests fail: change this encoder to match, or delete it and let the
crate encode every column.

Rules that are easy to miss when it has to be matched again:

- Page limits are checked after each step of 1,024 rows in a batch with nulls,
  and after at most 20,000 rows in a batch without nulls or with nothing but
  nulls. Steps start again at each batch.
- Indexes are packed with the bit width the dictionary has when the page ends.
- A literal run holds at most 63 groups of eight. A repeated run starts only
  at a group of eight equal values. The last group is padded with zeros.
- A text step is split when the values would pass what is left of the
  dictionary's 1 MiB, or 1 MiB of page once the dictionary is closed.
- A smallest value of zero is written as -0.0 and a largest as 0.0.
- Text bounds over 64 bytes are cut at a character. The upper one then has its
  last character raised by one, where that keeps the character's length.
- A page is stored uncompressed when compressing its values does not make them
  smaller than the values and levels together.

## The hash is seeded

Dictionary slots are found by open addressing. The seeds are drawn from the
standard library's `RandomState` for each encoder. A file cannot be written to
make its values collide, and since entries are numbered in the order they
appear, the seeds never reach the output.

## Threads and memory

A row group is admitted against the memory budget before it is encoded, and it
holds its charge until it is written. The charge is five times the size of its
input plus a fixed part for the encoders. The budget therefore admits one full
row group, with 32 MiB of input, at a time. Several smaller groups can fit
together, at most one for each thread.

If each thread had its own full row group, all but one would wait. The encoder
threads therefore share the columns of an admitted group, largest first, and the
thread that finishes the last column hands the group to the writer.

One thread can finish several small groups before the first is written, so the
budget for encoded pages belongs to the row group and not to the thread. This
page budget is 32 MiB for each group (`ENCODED_GROUP_BYTES`), or 4 KiB for each column
if that is more.

The figures of 32 MiB apply when the encoder has its full 512 MiB
(`ENCODE_MEMORY_BYTES`). With less memory, both shrink in proportion.

When a thread stops on a refusal, the writer collects the results still on their
way, so the refusal it reports is that thread's.

A table that the crate encodes has one thread for each group. The budget and its
refusals are the same for both.
