# WOFF2 `glyf` transform: how many fonts fall back

A TrueType font keeps its glyph outlines in the `glyf` table and the position of each glyph in the `loca` table. WOFF2 defines a transform that rearranges the two tables so that they compress better. Iqleb writes the transform only when its own reconstruction reproduces both tables byte for byte. Otherwise it writes the null transform (version 3): the two tables are stored unchanged and compressed with Brotli like every other table.

A file with the null transform is still a valid WOFF2, and no glyph data is lost. The cost is [file size](#size-cost). [The `glyf` and `loca` transform](fonts.md#the-glyf-and-loca-transform) describes the rule for all fonts. This page records how often that fallback happens, what it costs, and why the transform is not applied more widely.

## Measurement

The measurement was run on 2026-11-03 with a release build of `iqleb`, over the 112 `.ttf` and `.otf` files found under `/usr` and `/etc` of a development container. They include DejaVu, Liberation, FreeFont, Carlito, Caladea, JetBrains Mono, Inter, Vera and a few others. No network font set was available, and TTC files were not included.

| Group | Fonts |
| --- | --- |
| CFF outlines (no transform exists) | 48 |
| TrueType outlines, transform written | 0 |
| TrueType outlines, null transform written | 64 |

Every TrueType font in the set falls back. None of them is byte-identical to what a WOFF2 decoder produces. The fallback count (64 of 64) comes from the written directory flags.

### Causes of the fallback

A WOFF2 decoder rebuilds the two tables in one fixed packing, which this page calls the reference packing; [Decision](#decision) explains why. A font falls back when its tables are packed in another way.

A per-glyph simulation of the writer (flag packing, coordinate form, glyph padding) attributes the mismatches to three causes. A font can have several causes, and the counts per cause are approximate.

| Cause | Fonts |
| --- | --- |
| Flag runs: adjacent equal flags are stored separately, so the repeat convention differs | 31 |
| Coordinates are stored in a form larger or smaller than in the reference packing, for example a two-byte delta for a value that fits one byte | About 34 |
| Glyph offsets are not a multiple of four (two-byte padding) | 11 |

Padding is therefore a minor cause; the flag and coordinate conventions dominate.

### Size cost

The 64 fallback files were measured again with the exactness check bypassed.

| Output | Bytes | Share of the source TTFs |
| --- | --- | --- |
| Null transform (what Iqleb writes) | 19,429,536 | 45.5% |
| Transformed (not byte exact) | 17,081,624 | 40.0% |

The transform would make the WOFF2 files 12.1% smaller in total. Per font the saving ranges from 3.7% (a ten-glyph test font) to 16.8% (`LiberationSerif-Italic.ttf`), with a median of 12.8%.

## Decision

Iqleb keeps the fallback, because a conversion [carries every table byte for byte](fonts.md#what-is-carried-and-what-is-regenerated).

Exact output is not reachable inside the WOFF2 format for the fonts that fall back. The transformed streams carry no padding, no flag-run choice and no coordinate-form choice. A conforming decoder, Iqleb's or Google's, therefore always rebuilds the reference packing, and a font packed differently cannot come back byte for byte.

Two alternatives are not used:

- Writing the transform anyway, as `woff2_compress` does, would change table bytes. The glyphs would be the same but `glyf` and `loca` would not, which breaks the byte-for-byte rule.
- A per-glyph patch stored in the private data block would be read only by Iqleb. Any other decoder would hand back the reference packing. It would also be a new format feature without a known demand.

The accepted cost is the larger WOFF2 file given in [Size cost](#size-cost). It applies to TrueType fonts that do not have the reference packing, which in this set is all of them.

A change is not planned. It would be reconsidered only if fonts that fall back, from one producer, made up a large part of real input and maintainers accepted a change of the byte-for-byte rule.

## Implementation and tests

The writer is in `core/src/font/glyf.rs`, and the exactness check is in `glyf::transform`. To measure the transformed size of a font that falls back, bypass that check through `node scripts/mutation-sweep.mjs`, which restores the file afterward. The expected verdict of the script is `survived`, which means that the command it ran on the changed file succeeded.

Tests in `core/tests/font_formats/round_trips.rs` keep the fallback from changing silently:

| Test | Expected transform versions of `glyf` and `loca` |
| --- | --- |
| `the_glyf_transform_is_applied_when_it_reconstructs_the_table_exactly` | (0, 0) for a font that came out of a WOFF2 decoder |
| `the_glyf_transform_is_skipped_when_it_could_not_reconstruct_the_table` | (3, 3) for `latin-unpadded.ttf` |
| `cff_fonts_carry_no_outline_transform` | No transform for a font with CFF outlines |
