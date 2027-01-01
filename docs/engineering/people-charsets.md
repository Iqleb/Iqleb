# Legacy character sets in vCard and iCalendar

This page records which character sets the vCard and iCalendar reader decodes for a `CHARSET` parameter, where its tables come from, and why three multi-byte sets are refused. [vCard and iCalendar](../reference/formats/tabular/vcard.md#text-and-character-sets) lists the accepted names.

## Decoded character sets

The reader decodes these sets in-house, without a library:

| Character set | Source of the mapping |
|---|---|
| UTF-8 and US-ASCII | Read as UTF-8, or as windows-1252 when the bytes are not valid UTF-8 |
| ISO-8859-1 | Each byte maps to the same code point |
| windows-1252 | The mapping in `core/src/read/transcode.rs`, shared with other text readers |
| windows-1250, 1251, 1253, 1254, 1255, 1256, 1257 and windows-874 | The dBase code page tables in `core/src/read/code_page/tables.rs`, 128 entries each |
| ISO-8859-2 to ISO-8859-11 and ISO-8859-13 to ISO-8859-16 | 14 tables of 96 entries (1344 in total) for bytes 0xA0 to 0xFF, in `core/src/read/people/iso_tables.rs` |

In the ISO-8859 sets, bytes below 0xA0 map to the same code point, as the standard says. The ISO-8859 tables are generated from the Python standard library codecs `iso8859_N`.

A byte that a set leaves unassigned decodes to U+FFFD. The reader never fails on a bad byte, in these sets or in windows-1252.

## Refused character sets

Shift_JIS, GBK (GB2312) and Big5 are refused. The message names the declared set and advises `save the file as UTF-8`. This is a known gap.

Other readers decode these sets with the `encoding_rs` library: GBK and Big5 for delimited, fixed-width and caption text, and all three for mail. The vCard and iCalendar reader does not use the library.

The two ways to decode the sets were assessed under [Choosing a dependency](dependency-policy.md#choosing-a-dependency).

### In-house tables

Tables in the repository would be a large generated set, not a few hundred lines of well-specified code:

| Set | Mapped pairs |
|---|---|
| Shift_JIS (JIS X 0208) | About 6,900 |
| GBK | About 23,900 |
| Big5 | About 13,700 |

Together they are roughly 44,500 pairs, near 90 KB of `u16` data, plus state machines for the lead bytes. The Microsoft (cp932, cp936, cp950) and WHATWG mappings also differ, so the variant would have to be chosen.

### The `encoding_rs` library

| Property | Finding, for version 0.8.42 |
|---|---|
| License | `(Apache-2.0 OR MIT) AND BSD-3-Clause`, from the crates.io metadata and from `README.md` and `COPYRIGHT` in [hsivonen/encoding_rs](https://github.com/hsivonen/encoding_rs). `deny.toml` allows all of them |
| Minimum Rust version | 1.88, below the 1.90.0 of this repository |
| Usage restrictions | None found |
| Patents | Not confirmed. Neither the README nor `COPYRIGHT` makes a patent statement, and the BSD-3-Clause data license carries no patent grant. The patent terms of the WHATWG Encoding Standard were not confirmed from a primary source |

Under rule 4 of the policy, a library whose patent status cannot be confirmed from a primary source does not qualify. This assessment therefore chose the conservative option for the vCard and iCalendar reader: the three sets stay refused.

The library is a direct dependency of `iqleb-core` for the other readers, whose use was assessed separately.

## Fixtures and tests

- `core/tests/fixtures/people-charsets/` holds 22 pairs of files. `<label>.vcf` has the legacy bytes, and `<label>.utf8.vcf` is the same card in UTF-8, the reference. `core/tests/people/legacy_charsets.rs` compares them.
- `core/fuzz/corpus/vcard_read/charset_<label>` is one fuzz seed for each set.
- `core/tests/input_encoding_edges/code_pages.rs` checks the dBase tables in full against `core/tests/fixtures/code-pages/high_bytes.txt`. That file has one line for each page with the code points of bytes 0x80 to 0xFF, and `----` for a byte that the page leaves undefined. It is written from the Python 3.13 standard library codecs (`bytes([b]).decode('cp437')` and so on).
