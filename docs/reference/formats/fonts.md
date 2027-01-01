# Font formats

This page describes how Iqleb converts font files: the routes, what a conversion carries and regenerates, the limits and refusals, the notes, the inspection, and how the outputs were checked.

Iqleb converts between the two sfnt formats, TrueType (`.ttf`) and OpenType (`.otf`), and the two web wrappers around them, WOFF 1.0 (`.woff`) and WOFF 2.0 (`.woff2`). It also reads legacy Embedded OpenType (`.eot`) and unpacks TrueType and OpenType collections (`.ttc`, `.otc`) into one font per member.

Font conversion changes the container only. It does no subsetting, no instancing of variable fonts, no hinting or outline changes, no conversion between TrueType and CFF outlines, no renaming and no glyph edits. The [product boundaries](../../architecture/product-boundaries.md) record this limit.

## Routes

Every font route is a [beta route](../beta-routes.md).

| From | To | Default without `--to` |
|---|---|---|
| `.ttf`, `.otf` | `woff`, `woff2` | `woff2` |
| `.woff` | `ttf`, `otf`, `woff2` | `ttf` |
| `.woff2` | `ttf`, `otf`, `woff` | `ttf` |
| `.eot` | `ttf`, `otf`, `woff`, `woff2` | `ttf` |
| `.ttc` | `ttf`, `otf`, `woff`, `woff2` | `ttf` |
| `.otc` | `otf`, `ttf`, `woff`, `woff2` | `otf` |

EOT and collections are input only: Iqleb writes neither.

A font to its own format (TTF to TTF, WOFF to WOFF) is not a route, and neither is TTF to OTF or the reverse. Both would only rename a file, because the outline type is part of the font.

### Outline type

`.ttf` and `.otf` name the outline type of the font inside. A `ttf` target needs TrueType outlines and an `otf` target needs CFF outlines. A font with the other outline type is refused with `font-outline-mismatch`. The message names the formats that can hold the font, and nothing is written. For an EOT the rule applies to the font inside, and for a collection to each member.

Iqleb takes the outline type from the four-byte version at the start of the font, which WOFF and WOFF2 repeat in their header, and not from the tables that the font holds. `OTTO` counts as CFF; 0x00010000 and `true` count as TrueType. This also decides for a font that has neither TrueType outlines nor a `CFF ` table:

- A font with CFF2 outlines that starts with `OTTO` counts as CFF.
- A font without outlines, such as a bitmap or color emoji font, counts as TrueType when it starts with 0x00010000 or `true`.

The tables of such a font are carried byte for byte like those of any other font.

### Content decides the format

The file's content, not its extension, decides the format that Iqleb reads:

- An `.otf` file that holds TrueType outlines is read as TrueType.
- A `.ttc`, `.otc` or `.eot` file that holds a font of another kind is read as that font, and the desktop app inspects it as a single font. For a `.ttc` or `.otc` file, `--page` counts it as one member.
- A `.ttf` or `.otf` file whose content is a collection is refused with `font-collection`. The message names the `.ttc` and `.otc` extensions, which are the way to unpack it.
- A collection wrapped as WOFF, WOFF2 or EOT is refused with `font-collection` under any extension. Iqleb does not unpack it, and the message says so.

## Embedded OpenType

EOT is a small little-endian header followed by the font. Iqleb reads header versions 0x00010000, 0x00020001 and 0x00020002.

The header is checked as follows, and a file that fails a check is damaged:

- `EOTSize` must equal the file size.
- The magic number 0x504C must be where the specification puts it.
- The font data is the last `FontDataSize` bytes. Nothing may lie between the end of the header and the font data, except the two padding bytes of a version 0x00010000 file.

The font data is a TrueType or OpenType font. When the `TTEMBED_XORENCRYPTDATA` flag is set, every byte is XORed with 0x50 first. The font that comes out is the font that went in: its tables are carried byte for byte, and the [outline rule](#outline-type) applies to it.

### MicroType Express is refused

An EOT file with the `TTEMBED_TTCOMPRESSED` flag holds its font compressed with MicroType Express (MTX). Iqleb has no decoder for it and refuses the file with `font-eot-compressed`, stating the reason.

MTX is a Monotype codec whose patent position and licensing could not be verified from a primary source, and no open decoder with a cleared license exists. The [dependency policy](../../engineering/dependency-policy.md) says to build in-house what can be built, and to adopt a library only when its license and patents are cleared. The refusal is revisited only with a cleared source for MTX.

EOT files that are not compressed convert. `ttf2eot` and similar tools of the Internet Explorer era write such files.

### Header fields that are not carried

The header's own fields duplicate the font's `name`, `OS/2` and `head` tables and are not carried: the family, style, version and full names as UTF-16, panose, charset, weight, embedding permissions, and the Unicode and code page ranges.

Three parts of the header have no place in any output. Each part that is not empty is dropped and reported under [Notes](#notes):

- the root strings, which list the URLs allowed to embed the font
- the signature
- the EUDC font, a private-use character font

## Collections

A TrueType or OpenType collection (`ttcf`, header version 1.0 or 2.0) lists the offsets of up to 256 fonts that share tables. Each member becomes its own complete, standalone font. Iqleb reads the member's table directory from the collection, copies every table it names out of the shared data byte for byte, and writes the font like any other sfnt. Tables shared between members are therefore duplicated into each output. Each member keeps its own `name` table, so each output is the member as the producer defined it.

### Choosing members on the command line

Selection follows the fan-out of image frames and slides:

- Without `--page`, the first member is written. When the collection holds more than one, the `fontMemberChosen` [note](#notes) gives the member count.
- `--page N` converts the member with that zero-based index. A number outside the collection is refused with the error kind `frame-index-out-of-range`. A name is refused with `invalid-page-selector`, because members are numbered.
- `--page all` writes one output per member. Each is named like the input with the member number from 1, at least three digits wide: `msgothic.ttc` gives `msgothic-001.ttf`, `msgothic-002.ttf`, and so on. The names depend only on the input name and the member count.

Existing outputs follow the rules of every fan-out: they are refused unless `--overwrite` is given, and skipped with `--skip-existing`.

With `--page all`, a member whose tables are damaged, whose tables exceed the [limit](#limits-and-refusals) for one table or for all tables of a font together, or whose outlines do not match the target, fails its own output with its own error. The others still convert, and the run exits non-zero. A collection whose file is above the input size limit, or that fails one of the [checks on the collection header](#checks-on-the-collection-header), is refused as a whole, whichever member is selected.

### Converting every font in the desktop app

The desktop app offers "Convert every font" when the collection holds more than one member and the target is TTF, OTF, WOFF or WOFF2. Without it, the app converts the first member and shows the `fontMemberChosen` note.

The control runs the same fan-out as `--page all`, with the output rules of the other desktop fan-out routes:

- There is one output per member, named `family-001.woff2`, `family-002.woff2`, and so on. The outputs go next to the collection, or into the folder chosen under "Save to".
- When a name is already taken, the output takes the next numbered name and the existing file is neither overwritten nor removed. Only when "If it exists" is set to "Replace" does the new file replace the old one.
- Each finished member appears as a row.
- Cancel acts between members: a member that is already converting finishes, and the rest return `cancelled`.

Unlike the command line, the desktop app removes the members that the run wrote when any member fails or the run is canceled, so that no partly written set is left behind. The removed members come back as `cancelled` after Cancel and as `member-rolled-back` errors after a failure. Files that existed before the run are never removed, and an output that replaced an existing file stays. To keep the finished members, tick "Keep the fonts already written if the run fails or is cancelled". Each output is written atomically.

### Checks on the collection header

The collection header and the directory of every member are read before the tables of any member are copied. A collection that fails one of these checks is refused:

- The member count, and the directory offset, the font version and the table count of every member, are checked against the file and the [limits](#limits-and-refusals).
- The table data that all members declare together must stay within the limit for `font-collection-bytes`.
- Member directories must not overlap each other or the header.

These checks apply to the selected member alone:

- A table may be shared between members, but it may not lie inside the header or any member directory.
- The tables of one member may not overlap.

A version 2.0 header can carry a digital signature (`DSIG`) over the whole collection. A single font cut from the collection cannot carry that signature, so it is dropped and reported under [Notes](#notes).

## What is carried and what is regenerated

Table contents are carried byte for byte. Converting TTF to WOFF2 or WOFF and back gives a file whose every table has the bytes of the original, apart from the `head.checkSumAdjustment` case in the table below. The tests do this for Latin, Arabic and CJK fonts, a variable font, a CFF font and a font with WOFF metadata.

| Field | Rule |
|---|---|
| Table directory | Sorted by tag. Offsets are regenerated. An empty table is kept, and its offset may point anywhere up to the end of the file. |
| Table data in an sfnt | Written in the [order](#table-data-order) that the OpenType specification recommends. Each table is padded with zero bytes to four. |
| Table checksums | Recomputed from the table bytes for every sfnt and WOFF directory, with `head.checkSumAdjustment` zeroed for the `head` table's own checksum. |
| `head.checkSumAdjustment` | Recomputed for the file when an sfnt is written, as the OpenType and WOFF2 specifications require. It is the only table field that can differ from a source whose layout was different. WOFF and WOFF2 carry `head` as it is. |
| `searchRange`, `entrySelector`, `rangeShift` | Recomputed. |
| WOFF `majorVersion`, `minorVersion` | Carried between WOFF and WOFF2. From an sfnt they are the two halves of `head.fontRevision`. |
| WOFF header sizes | `length`, `totalSfntSize` and each table's packed and original length are recomputed. |
| Metadata and private data | Carried between WOFF and WOFF2; see [Notes](#notes). |

The output is deterministic: the same input and the same Iqleb version write the same bytes.

### Table data order

The order is the one that the OpenType specification recommends and `fontTools` writes. A font with a `CFF ` table takes the second order; every other font, one with CFF2 outlines included, takes the first.

| Font | Order |
|---|---|
| Without a `CFF ` table | `head`, `hhea`, `maxp`, `OS/2`, `hmtx`, `LTSH`, `VDMX`, `hdmx`, `cmap`, `fpgm`, `prep`, `cvt `, `loca`, `glyf`, `kern`, `name`, `post`, `gasp`, `PCLT`, then the other tables by tag, and `DSIG` last |
| With a `CFF ` table | `head`, `hhea`, `maxp`, `OS/2`, `name`, `cmap`, `post`, `CFF `, then the other tables by tag, and `DSIG` last |

## WOFF

Each table is compressed with zlib at the best level. It is stored uncompressed when compression does not make it smaller, as the specification requires (`compLength` equal to `origLength`). The extended metadata block is compressed with zlib, and the private data block is copied.

On reading:

- The header `length` must equal the file size, and `reserved` must be zero.
- Every block that holds data must start on a four-byte boundary, and no two of them may overlap.
- An empty table may be placed anywhere up to the end of the file.
- Each table is inflated to exactly its declared length. A table that inflates to more or less is damage.

## WOFF2

All tables are compressed together as one Brotli stream. Iqleb writes Brotli quality 11 (quality 9 when the tables total more than 8 MiB), window 22 and the font mode. The compressed block is padded to four bytes before the metadata and private blocks, which start on four-byte boundaries.

Iqleb writes and reads one font per file.

### The `glyf` and `loca` transform

Iqleb applies the transform when it reconstructs the two tables exactly, and only then. After building the transformed table, Iqleb reconstructs it with its own reader and compares the result with the original `glyf` and `loca` bytes. If they differ in any byte, the font is written with the null transform (version 3), which is still a valid WOFF2.

The reconstruction writes simple glyphs with the flag packing and four-byte glyph padding of Google's reference implementation. The transform is therefore applied to fonts that came out of a WOFF2 decoder and to other fonts written that way. A font whose glyph data was packed differently, such as one with two-byte padding, falls back to the null transform.

Each of the 64 TrueType system fonts that were measured falls back. With the transform their WOFF2 files would be about 12% smaller in total (3.7% to 16.8% per font); see [the glyf packing measurements](fonts-woff2-glyf-packing.md).

Fonts with CFF outlines carry no transform.

On reading, the size that the directory states for a transformed `glyf` is not compared with the rebuilt table. The transform does not carry the flag packing or the padding, so another encoder may state the size of its own packing. The rebuilt `loca` must have the stated size, which follows from the glyph count and the offset format. The rebuilt tables are held to the table and total [limits](#limits-and-refusals).

### The `hmtx` transform

Iqleb reads the `hmtx` transform, a table whose left side bearings are rebuilt from the glyph boxes, and does not write it. A transformed `hmtx` needs a transformed `glyf`. Its flags must say that at least one array is omitted, and no reserved bit may be set.

### Table directory

The 63 known table tags use the one-byte form; other tags carry four bytes. `loca` follows `glyf`. A transform version that the specification does not define is damage.

### Deviation from the encoder requirements

Section 5 of the W3C Recommendation of 2024-08-08 requires a WOFF2 encoder to set bit 11 of `head.flags` and to drop the `DSIG` table. Iqleb does neither, because it carries tables byte for byte.

## Limits and refusals

A font is read whole, after its declared sizes are checked against the limits. Every declared size is checked before the memory for it is requested.

| Limit | Value | Kind |
|---|---|---|
| Tables in a font | 512 | `font-table-count` |
| One table | 128 MiB | `font-table-bytes` |
| All tables together, declared, also the input file | 256 MiB, or a quarter of the conversion's [memory share](tabular/parquet-arrow.md#conversion-memory) when that is smaller | `font-total-bytes` |
| Extended metadata or private data | 16 MiB | `font-block-bytes` |
| Fonts in a collection | 256 | `font-collection-members` |
| Table data the fonts of a collection declare together, shared tables counted for each font that uses them | 4 GiB | `font-collection-bytes` |

### Refusal kinds

A refusal has the error kind `font-refused`, with `errorFields.refusal` and `errorFields.message`. `errorFields.refusal` is one of these kinds:

| Kind | When |
|---|---|
| `font-collection` | A collection reached a path that reads one font: a `.ttf` or `.otf` file, a WOFF or WOFF2, the font data of an EOT, or the command line's `inspect`. |
| `font-collection-members`, `font-collection-bytes` | The collection exceeds a limit. |
| `font-eot-compressed` | The EOT is compressed with MicroType Express. |
| `font-outline-mismatch` | The target holds the other outline type. |
| `font-table-count`, `font-table-bytes`, `font-total-bytes`, `font-block-bytes` | The font exceeds a limit. |

A `--page` value that selects no member is not a font refusal; it has [its own error kinds](#choosing-members-on-the-command-line).

### Damaged fonts

Damage is `read-failed` with `the font is damaged: <reason>`. The reasons include:

- a table outside the file
- overlapping tables
- a repeated tag
- a header that disagrees with the file length
- a transformed glyph stream that does not match its directory
- a bounding box or point count that cannot be valid

Compressed data is decompressed through a reader that stops one byte past its declared size. A table, the Brotli stream or the metadata that holds more than it declares is therefore damage, not an allocation.

## Notes

`--fail-on-loss` refuses a loss before anything is written.

| Kind | Loss | When |
|---|---|---|
| `fontBlocksDropped` | yes | The font had a block that the output has no place for. There is one note per block, and `columns` names it. |
| `fontMemberChosen` | no | A collection with more than one member was converted without `--page`, so only the first member was written. `count` is the number of members. `--page all` writes every member. |

`fontBlocksDropped` names these blocks:

| Source | Target | Name in `columns` |
|---|---|---|
| WOFF or WOFF2 with extended metadata or private data | TTF or OTF | `extended metadata`, `private data` |
| EOT with root strings, a signature or an EUDC font that is [not empty](#header-fields-that-are-not-carried) | every target | `EOT root strings`, `EOT signature`, `EOT EUDC font` |
| Member of a version 2.0 collection with a signature | every target | `collection signature` |

## Inspection

`iqleb inspect` prints a summary of one font, and `inspect --json` carries the same as `font`:

| Field in `font` | Content |
|---|---|
| `format` | The format that was read |
| `outlines` | `TrueType` or `CFF`, by the [outline rule](#outline-type) |
| `variable` | Whether the font has an `fvar` table; the text output prints `variable` for such a font |
| `tables` | The table list, each with `tag` and `bytes` |
| `glyphCount` | The glyph count from `maxp` |
| `family`, `style` | The names from the `name` table, the typographic names when present |
| `license` | The license string (`name` ID 13) |
| `metadataBytes`, `privateBytes` | The sizes of the metadata and private blocks |

### Inspecting a collection

Only the desktop app inspects a collection. The command line's `inspect` refuses one with `font-collection`, and the message names `--page all`, the conversion that unpacks every font.

The desktop inspection describes the first member and adds two fields, which a single font does not have:

- `members` is the member count.
- `memberFonts` holds one `{ family, style, outlines, glyphCount }` per member in file order, for the first 32 members. `family`, `style` and `glyphCount` are left out when the member does not state them.

`members` keeps the full count, so a longer collection is recognized by `members` being larger than the list. Each listed member is read as a conversion reads it, so the inspection refuses a collection whose listed member cannot be read, with that member's error.

### Which name is reported

Name strings are taken from Windows and Unicode records, and from Macintosh Roman records that are plain ASCII. They are cut at 4,096 characters.

Windows records come first, then Unicode, then Macintosh. Among the records of one platform, the US English one (language `0x0409` on Windows, 0 on Macintosh) comes before the others, so Arial Bold is reported as `Bold` and not as the Catalan `Negreta`. A font without an English name reports the first name it has.

## Dependencies

WOFF uses `flate2`, which other parts of the workspace use too. WOFF2 uses the `brotli` crate (rust-brotli, BSD-3-Clause and MIT) for the Brotli codec. Nothing else is imported: the sfnt, WOFF and WOFF2 containers and the `glyf`, `loca` and `hmtx` transforms are written in the repository.

The evidence for adopting `brotli` covers:

- its license
- the W3C WOFF2 royalty-free commitments, by Google for Brotli and by Monotype Imaging for WOFF2
- the empty IETF IPR record for RFC 7932
- its popularity and maintenance

## Verification

These checks use programs that are not part of the product. None of them is a dependency. Except for the [published fonts](#published-fonts), whose record lists its own versions, the Python packages ran in throwaway virtual environments outside the repository, in these versions: `opentype-sanitizer` 9.2.0 (`ots-sanitize`, the Chromium font sanitizer), `fonttools` 4.68.0 and `brotli` 1.2.1.

No real EOT file from a 2000s producer and no real CJK collection from a system font are in the repository, because their licenses do not allow it. The [fixtures](#fixtures) are synthetic.

### Sanitizer and independent readers

Iqleb's WOFF2 and WOFF output for the fixtures loads in `fontTools` with every table equal to the source, and passes `ots-sanitize` without error. `fontTools`, and FreeType through `fc-scan`, read its sfnt output.

`ots-sanitize` 9.2.0 accepted each output listed here, with "File sanitized successfully":

- The output of every conversion among TTF, OTF, WOFF and WOFF2 that Iqleb performs, over `latin.ttf`, `arabic.ttf`, `variable.ttf`, `cff.otf`, `latin.fonttools.woff`, `latin.fonttools.woff2`, `cjk.fonttools.woff`, `cff.fonttools.woff2`, `metadata.woff`, `metadata.woff2` and `variable.fonttools.woff2`. That is TTF to WOFF and WOFF2, OTF to WOFF and WOFF2, WOFF and WOFF2 to TTF or OTF by outline type, and WOFF to WOFF2 and back.
- The OTF files converted back from the CFF WOFF and WOFF2 that were written from `cff.otf`.
- Every member of `cjk-pair.ttc`, `cff-pair.otc` and `mixed.ttc`, with exit status 0. These are seven files: `convert --page all` unpacks six members as TTF or OTF, and `--to otf --page 2` unpacks the CFF member of `mixed.ttc`, which a TTF target cannot hold.
- The WOFF2 output for `latin.eot`, `latin-xor.eot`, `latin-v1.eot`, `latin-v2.eot` and `cjk.eot`, with exit status 0.

The only warning in these runs is `glyf: Bytecode length is bigger than maxp.maxSizeOfInstructions 0` (glyph 0), printed once for every TrueType font. The source fixture `latin.ttf` prints it too, so it comes from the synthetic fixture generator and not from the readers or writers.

TTF to OTF and OTF to TTF, which are not routes, and the routes with an outline mismatch (`font-outline-mismatch`) are refused by design, so they have no output to check.

These `ots-sanitize` runs cover only the synthetic fixtures. Other fonts are covered under [Public font](#public-font) and in the [font interoperability record](../../engineering/font-interop.md).

### WOFF2 output compared with fontTools

Byte-for-byte equality with `fontTools` is not meaningful. Its WOFF2 writer is not the reference encoder and chooses different Brotli parameters and padding, so its bytes differ from Iqleb's, while every table decodes equal to the source in both. For `latin.ttf`, Iqleb writes 1,768 bytes and `fontTools` 1,620.

The check is instead that every table of Iqleb's WOFF2 output equals the source font's table when `fontTools` reads it back. This holds for `latin.ttf`, `arabic.ttf`, `variable.ttf`, `cff.otf` and the [public font](#public-font).

### WOFF2 output compared with Google's encoder

On 2026-12-24 `woff2_compress` 1.0.2 (Ubuntu package `woff2` 1.0.2-2build1, development only) and Iqleb wrote WOFF2 from the same eight fonts. No pair is byte-identical.

Google's `woff2_decompress` returned every table of Iqleb's eight files equal to the source, apart from `head.checkSumAdjustment`. Iqleb read Google's eight files to the tables that Google's own decoder gives, apart from `head.checkSumAdjustment`.

| Font | Iqleb, bytes | Google, bytes | Iqleb's `glyf` transform |
|---|---|---|---|
| `latin.ttf` | 1,768 | 1,636 | skipped |
| `latin-unpadded.ttf` | 1,748 | 1,636 | skipped |
| `arabic.ttf` | 2,080 | 1,864 | skipped |
| `variable.ttf` | 768 | 772 | skipped |
| `cjk.ttf` | 13,292 | 11,628 | skipped |
| `cff.otf` | 508 | 504 | none for CFF |
| `PressStart2P-Regular.ttf` | 32,936 | 29,740 | skipped |
| `latin.fonttools.woff2` unpacked to TTF | 1,636 | 1,636 | applied, same table directory |

The encoders differ in three ways:

- The `glyf` transform. Google always writes it, so its files can give back other `glyf` or `loca` bytes than the source (in `latin.ttf`, `arabic.ttf` and `cjk.ttf` only `glyf` differs). Iqleb writes it only when it is exact, and accepts the larger file on purpose; see [the glyf packing measurements](fonts-woff2-glyf-packing.md).
- The Brotli stream. The streams differ even where every table and the directory agree: in the last row of the table Iqleb's stream has 1,552 bytes and Google's 1,554. Padding to a multiple of four bytes makes both files 1,636 bytes long.
- The tables that the W3C Recommendation has an encoder change. Google sets bit 11 of `head.flags` and drops `DSIG`; Iqleb [does neither](#deviation-from-the-encoder-requirements).

### Published fonts

On 2026-12-25 fonts from real producers were compared with independent programs, table by table: see the [font interoperability record](../../engineering/font-interop.md).

### Public font

`scripts/corpus/manifest.json` pins `ofl/pressstart2p/PressStart2P-Regular.ttf` from `google/fonts` at commit `6c1dbe27dcf7d817d4b62cec033ba77fa8e2a5ec` (SHA-256 `034c77f1…e017d`, 118,204 bytes). Its license was read from the file `OFL.txt` in the `ofl/pressstart2p` directory of the `google/fonts` repository at that commit (SIL Open Font License 1.1, SHA-256 `705960c3…44b0`). Fonts whose license file could not be read from the source repository were not used.

The font was converted to WOFF and WOFF2 and back to TTF. All four outputs pass `ots-sanitize` with no warning, and the WOFF and WOFF2 tables equal the source. After the round trip to TTF only the `head.checkSumAdjustment` bytes differ, because the whole-file checksum is recomputed.

### Fuzzing

The `font_decode` target ran clean for 1,800 seconds and 84,932 executions ([fuzz campaigns](../../engineering/fuzz-campaigns.md)). The budget is 600 seconds or more per target, so the run covers it.

## Implementation and tests

The engine is `core/src/font/`. The number of members that an inspection lists is `MAX_MEMBER_FONTS`. Font conversions report progress through the same `Progress` type as the archive and video routes.

### Fixtures

The fixtures in `core/tests/fixtures/fonts/` are synthetic and hold no third-party glyph data.

- `generate.py` beside them makes the fonts with `fontTools` 4.68 and its `brotli` module. With them are WOFF and WOFF2 files that `fontTools` wrote as an independent producer.
- `generate-containers.py` writes the collections with `fontTools` (`TTCollection.save` with shared tables): `cjk-pair.ttc` (two members that share their glyph, metric and `cmap` tables), `cff-pair.otc`, and `mixed.ttc` (TrueType, TrueType and CFF members).
- `generate-containers.py` also writes the EOT files `latin.eot`, `latin-xor.eot`, `latin-v1.eot`, `latin-v2.eot`, `latin-mtx.eot` and `cjk.eot`, with a small writer that follows the layout of the `ttf2eot` tool and the W3C EOT submission.

### Tests

| Path | What it covers |
|---|---|
| `core/tests/font_formats/` | Round trips; foreign-file reads; a synthetic builder that exercises every coordinate width of the `glyf` transform, composite glyphs, overlap flags and long `loca`; the `hmtx` transform for each flag combination; the inspection; and hostile inputs: offsets beyond the file, overlapping tables, repeated tags, oversized declarations, expansion beyond the directory, and every truncation and every single-byte change of the fixtures |
| `core/tests/font_formats/collection_members.rs` | `members` and `memberFonts` in the inspection of a collection, and their absence for a single font |
| `core/tests/font_hostile/` | The hostile corpus by defect class: directory and wrapper-block overlap, checksum and length lies, zlib and Brotli bombs, `glyf` transform stream sizes and table-count limits; it also replays the pinned `font_decode` seeds it generates |
| `core/tests/font_hostile/eot_container.rs`, `core/tests/font_hostile/collection_directory.rs` | The hostile corpus for the EOT and collection readers by defect class: size, version, magic, name, root string, signature and EUDC lies, the MTX flag, XOR on data that is not XORed, nested containers, member counts, directory offsets, overlapping or shared directories, tables inside headers or other directories, the aggregate ceiling, and every truncation and every changed header byte |
| `core/tests/font_hostile/cancellation.rs` | Cancels from the progress callback at each stage boundary (decode, transform, encode, commit) and checks that no output or staging file remains |
| `core/tests/font_memory.rs` | Peak allocation for bombs and at N and 8N input sizes, also for the EOT and collection readers and for the bomb at the aggregate ceiling |
| `cli/tests/font_routes.rs` | The routes through the binary |
| `core/fuzz/`, target `font_decode` | All readers, EOT and every member of a collection included, and both writers |
| `core/tests/fuzz_conversions.rs` | Replays the seeds of `font_decode` |
