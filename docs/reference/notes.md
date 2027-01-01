# Conversion notes and the fidelity policy

A conversion that succeeds can still change how data is represented. Iqleb reports many such changes, but not all of them, as a note: a line of text plus structured details (`kind`, `key`, `columns`, `count`). This page lists every note kind, says which kinds are losses, and describes the `--fail-on-loss` option.

The command line prints each text as a `note:` line on standard error. With `--json`, the result lists the texts in `notes` and the details in `noteDetails`; see [Notes](cli/json-schemas.md#notes). The desktop app words most notes itself; see [Desktop notices](notices.md).

A successful conversion without a note can still have changed something: a guessed number in a CSV loses its trailing zeros, for example, without one ([what can go wrong](../../README.md#what-can-go-wrong)).

By default a note stops nothing: the conversion finishes and publishes its output.

## What counts as a loss

A kind is a loss when the output cannot reproduce what the source held: a value, a null or empty distinction, a type, or an appearance. So `typeNormalized` is a loss although it keeps every value: the type is gone.

A kind that only reports a choice, such as a selected frame or a renamed blank header, is not a loss. Neither is `numbersAsText`, which writes single cells as text to keep every digit. One choice is a loss: `sheetChosen`, because the data in the other sheets is not in the output.

## Note kinds

The Loss column is the classification that [`--fail-on-loss`](#--fail-on-loss) applies.

### Reading tables and JSON

| Kind | Loss | Meaning |
|---|---|---|
| `jsonWrapper` | no | The records were read from the largest array under a key of a top-level JSON object. |
| `jsonListsLeftOut` | yes | A top-level JSON object holds more than one array of objects. Only the largest was read; the note counts the others and names up to 12 of them. |
| `jsonMembersLeftOut` | no | A top-level JSON object holds other members beside the array that was read, such as a version number. The note counts them and names up to 12. A member that is `null`, an empty array and the arrays that `jsonListsLeftOut` counts are not included. |
| `sparseColumns` | no | JSON or JSONL records share few keys: the table has at least 16 columns and at most one sixteenth of its cells hold a value. `count` is the column count. The output is unchanged. The command line prints the note and `--json` lists it in `notes`; the desktop app does not show it. See [JSON and JSONL](formats/tabular/json.md#records-with-different-keys). |
| `typeRecovery` | no | A column was read as text because values did not fit the inferred type; every value is kept. `columns` lists the columns in file order. |
| `declaredTypeFallback` | no | A column declared with a type that cannot parse every value was read as text; every value is kept. |
| `missingMarkersAsText` | no | Columns holding missing-value markers were read as text; every value is kept. |
| `nonTabular` | no | The input is not tabular. |
| `suggestedDelimiter` | no | A different delimiter would parse the input better. |
| `detectedEncoding` | no | The input had no byte order mark and was not UTF-8, and was read with the code page its bytes showed. The desktop batch list attaches it; the command line prints its own note instead. |
| `titleLineAsHeader` | no | A first line with one value and then empty fields was read as the header row; delete the title lines if a later line names the columns. |
| `blankHeaderRenamed` | no | A blank header was renamed to avoid a collision; the data is unchanged. |
| `sheetChosen` | yes | A workbook, database or other input with several tables was converted without `--sheet` or `--table`, so only one sheet or table was written. `count` is how many others were not converted. See [One sheet or table chosen](#one-sheet-or-table-chosen). |
| `emptySheetsSkipped` | no | `--sheet all` printed a workbook into one PDF and left out the worksheets that hold no values; `count` is how many and `columns` holds their names. |
| `uncalculatedFormulas` | no | Formula results were read from stored values that may never have been calculated. |
| `deletedRecordsSkipped` | no | A dBase table held records flagged as deleted; they were skipped and `count` is how many. |
| `embeddedBinaryNotCarried` | yes | A vCard held embedded photo, logo, sound or key properties; they are not carried, and the note counts them. The command line, `--json` and the desktop app show it. |
| `calendarPartsDropped` | yes | A calendar held components that a table row cannot hold, such as reminders (`VALARM`); the note counts and names them. See [iCalendar tables](formats/tabular/vcard.md#icalendar-tables). The command line, `--json` and the desktop app show it. |
| `statisticalFileReport` | no | A statistics-package file (Stata or SAS transport) or an XML records file was read. The note gives its release, member or record element, its size, and its label counts and missing-value counts by kind. For XML it also gives the root values and always-empty elements that are not in the output. `columns` lists the labeled columns and `count` the missing cells; the data is not relabeled. The command line and `--json` show it; the desktop app hides it. |
| `labelsLeftOut` | yes | A Stata variable label or value-label table, or a SAS variable label, was left out, because no output except Parquet and Arrow IPC has a place for it. `columns` lists the columns that lost a label and `count` how many; the stored values are written unchanged. A Parquet or Arrow IPC file that Iqleb wrote with such labels gives the note too when it is converted on. A SAS display format alone gives none. See [Stata and SAS transport files](formats/tabular/stata-sas.md#labels). |
| `geodataReport` | no | A GeoJSON, GPX, KML, KMZ, Shapefile or GeoPackage file was read. The note gives its feature and vertex counts, its coordinate system, how many features had no geometry, and whether a GeoJSON `FeatureCollection` had a `name`, which is left out. It also says that, of the table outputs, only Arrow IPC and Parquet keep the coordinate system, as the `crs` metadata of the `geometry` column. `key` is the coordinate system and `count` the features without geometry. The command line and `--json` show it; the desktop app hides it. |
| `geodataDropped` | yes | Content of a GeoJSON, GPX, KML, KMZ, Shapefile or GeoPackage file that a table or the target format cannot hold was counted and left out. `count` is the total. See [Map content left out](#map-content-left-out). |

### Writing tables and values

| Kind | Loss | Meaning |
|---|---|---|
| `typeNormalized` | yes | A column was written as another type, and that change keeps every value and its meaning, such as a decimal written as text (ORC timestamps are an exception); see [Changed columns](#changed-columns). Classed as loss because the output no longer has the column's type. |
| `valueDetailLost` | yes | Converting a column's type cut digits or dropped part of what its values mean, such as a time zone; see [Changed columns](#changed-columns). |
| `integerPrecision` | yes | Integers past 2^53 read from a workbook were written as the nearest double in XLSX or ODS. |
| `decimalPrecision` | yes | Decimals with more than about 15 significant digits were written as doubles in XLSX, or were read as a float64 column from a delimited file that a double cannot hold exactly. |
| `timestampPrecision` | yes | Timestamps lost digits the output cannot hold: rounded to the nearest Excel date serial in XLSX, or cut to the millisecond in BSON. Distinct timestamps can become identical values. |
| `timestampZoneDropped` | yes | Timestamps read from a delimited file ended in `Z` or `+00:00`; the instant is kept, but the column is a timestamp without a zone, so the output no longer says the times are UTC. The note names each column and counts its cells. |
| `serialDatesKept` | yes | Dates outside the Excel range were kept as serial numbers in a text column. |
| `nonFiniteEmptied` | yes | NaN or infinite floats were written as empty cells. |
| `nonFiniteAsText` | yes | NaN or infinite floats were written as text: in JSON, JSONL, MessagePack, BSON and CBOR for float columns and nested columns, and in CSV, TSV, PSV, delimited text, XLSX and ODS for floats inside nested columns, which those outputs write as JSON text. |
| `emptyStringsAsNull` | yes | Empty strings were written as empty cells that read back as null. |
| `emptyObjects` | no | Empty JSON objects were written as the text `{}`. |
| `emptyTableColumnsNotStored` | yes | A table with no rows was written to a format that does not store column names or types. |
| `numbersAsText` | no | Whole numbers of more than 15 digits, and codes such as `1E5`, were written to `.xlsx` or `.ods` as text so every digit is kept; `SUM` skips these cells. |

### Images

| Kind | Loss | Meaning |
|---|---|---|
| `multiFrame` | no | Emitted by `inspect` only: a multi-frame image's conversion keeps its first frame unless `--page` selects another or `--page all` fans every frame out. Not classed as loss because the user can choose the frames. |
| `frameChosen` | no | Emitted by `convert` (`count` is the frame count) when a multi-frame image is converted without `--page` and so keeps its first frame, including the first-frame page of a PDF. An explicit `--page N` and `--page all` emit no note. Not classed as loss because the user can choose the frames. |
| `transparencyFlattened` | yes | Transparent pixels were flattened onto white because the target cannot store them. |
| `colorProfileDropped` | yes | The ICC profile was dropped, so colors may shift. |
| `colorModeConverted` | yes | A Photoshop composite stored in CMYK was converted to RGB with the fixed formula in [Photoshop Composite](formats/images/decoders-and-beta-formats.md#photoshop-composite-beta), without its color profile, so colors may differ from what Photoshop shows. |
| `cameraDataNotCarried` | no | The picture holds EXIF data about how it was taken, and the new file does not carry it. See [Camera data](#camera-data). |
| `rawPreviewOnly` | yes | A camera RAW file was converted from its own embedded preview. The sensor data was not read, and Iqleb did no demosaic, white balance, color matrix or tone step. See [Camera RAW Preview](formats/images/decoders-and-beta-formats.md#camera-raw-preview-beta). |
| `rawPreviewColourUntagged` | yes | The embedded preview declares a color space other than sRGB (EXIF `ColorSpace` 65535 or interoperability index `R03`, usually Adobe RGB) but carries no ICC profile. Its pixels were carried unchanged, so colors can look muted in viewers that assume sRGB. |
| `gifBytesSkipped` | yes | The GIF block filter dropped bytes between two blocks that start no block (not `0x21`, `0x2C` or `0x3B`), so a damaged GIF can convert with fewer frames than the original held. `count` is how many bytes it dropped in the part of the file the conversion read. A GIF with no such bytes, and `inspect` of any file, give no note. [Known only after decoding](#losses-found-while-converting). See [Image Formats](formats/images.md). |
| `svgFeaturesIgnored` | yes | An SVG held scripts or event handlers, animation or `foreignObject` content. The picture was drawn without them, as a static image, and `count` is how many of those three kinds it held. |
| `svgRasterisedInPlace` | no | A vector PDF made from an SVG holds parts that PDF cannot draw exactly as pictures in place. `count` is the number of parts and `key` lists their kinds. See [SVG parts drawn as pictures](#svg-parts-drawn-as-pictures). |

### Documents, PDF and presentations

| Kind | Loss | Meaning |
|---|---|---|
| `documentScope` | no | An inspection covers a bounded part of a document. |
| `contentLeftOut` | yes | A reader met content it does not read and left it out. `key` names the construct and `count` says how many there were, one note per construct. See [Content a reader left out](#content-a-reader-left-out). |
| `missingGlyphs` | yes | A table or a deck printed to PDF, or a slide drawn to an image, held characters that no bundled font covers (CJK, Hangul, emoji, private use). Each prints as a box and maps to U+FFFD in the PDF's text layer; `count` is how many, and the note lists the first 20 code points with their page (a slide, for a deck). |
| `pdfTablesDetected` | no | Tables detected in a PDF were written, as sheets of a workbook or one table per file. `columns` lists the names of the written tables and `count` their number; the text gives each table's rows, columns, direction and confidence. |
| `pdfTablesLowConfidence` | no | Tables written all the same that the detector could not confirm (a rotated page or only two rows). `columns` lists the sheets. |
| `pdfSlidesPositioned` | no | Present on every PDF to PPTX conversion: each page became one slide of the page's size, text lines became positioned text boxes (sized from the line height; font names, bold, italic and RGB colors are carried, font files are not embedded), images became pictures and rectangular tables became tables. No master, layout or editable structure was recovered. `count` is the number of pages. |
| `pdfGraphicsNotReproduced` | yes | A PDF converted to PPTX painted vector drawings, shadings or other path painting, none of which is reproduced; the PDF reader does not model them and no region is rasterized. `count` is the number of pages with such painting; `--fail-on-loss` refuses before anything is written. |
| `slideChosen` | no | A deck converted to images without `--page`: only the first slide was written; `count` is the number of slides. `--page all` writes every slide, and the desktop's “Convert every slide” control does the same; the desktop shows this note only when a single slide was converted. |
| `slideObjectsUnsupported` | yes | A deck held objects the slide renderer cannot draw (chart, SmartArt, OLE object, media, ink, 3D model, EMF or WMF picture, another picture format, an unsupported shape geometry, an undecodable picture). Each is a labeled gray box at its frame in a PDF or an image. In a PPTX output, this note lists only the [unsupported objects](formats/presentations.md#unsupported-odp-objects), which are left out; a shape with an unsupported geometry is written as a rectangle and listed in `slideContentNotDrawn` instead. The note lists kind and slide numbers; `count` is how many kinds. |
| `slideContentNotDrawn` | yes | A deck held content that the output leaves out or changes, such as animations, transitions, speaker notes, comments, fills that cannot be drawn, rectangular gradients drawn circular, or bold and italic text without a bundled face. The note lists each with its slides; `count` is how many features. See [Content that is not drawn](formats/presentations.md#content-that-is-not-drawn) for PDF and image output and [Converting ODP to PPTX](formats/presentations.md#converting-odp-to-pptx-beta) for PPTX output. |
| `slideFontsSubstituted` | no | Deck fonts were drawn with bundled fonts (Calibri with Carlito, Arial with Arimo, anything else with the Noto Sans chain), so line breaks can differ. The note lists each font and its slides; `count` is how many. |
| `hiddenSlidesIncluded` | no | Hidden slides were written to the PDF or the images as authored. The note lists them; `count` is how many. |

### Captions

| Kind | Loss | Meaning |
|---|---|---|
| `captionConstructsDropped` | yes | A caption construct the target format cannot express was left out and its cue text kept: one note per construct, with `key` naming it (for example `voice-span`, `cue-settings`, `position-tag`, `id-tag`, `end-time`) and `count` how many. The desktop app lists them all in one translated notice. See [Captions](formats/captions.md#fidelity-report). |
| `captionTimesRounded` | yes | A caption time that is not a whole centisecond was rounded to the nearest centisecond because ASS, SSA and LRC hold no finer time (`key` is `centisecond`), or to the nearest frame because MicroDVD holds frame numbers (`key` is `frame`); `count` is how many cues had a time changed. See [Captions](formats/captions.md#timing). |
| `captionTextAsMarkup` | yes | A reader takes cue text for formatting or timing, such as `<b>` in SRT, `{y:b}` in MicroDVD, `<00:05.00>` in LRC or a full timing line in SBV. The `key` names the format and `count` gives the number of affected cues. See [Captions](formats/captions.md#markup) and [Literal bars in MicroDVD](#literal-bars-in-microdvd). |
| `captionTimingKept` | no | Caption cues end where they start, end before they start, start before the cue ahead of them, or overlap it; `key` is `zero-duration`, `negative-duration`, `out-of-order` or `overlapping` and `count` how many. The times are written as the input gives them. Reading LRC also gives `derived-end`, `offset` and `offset-clamped`. |
| `captionTextEmpty` | no | Captions exported to `plain-text` hold no cue text, so the output file is empty. The desktop app shows it as a translated notice in every interface language; the command line and `--json` carry the same note. |

### Audio

| Kind | Loss | Meaning |
|---|---|---|
| `audioResampled` | yes | An audio stream was resampled, as requested or because the target cannot hold its rate (FLAC holds up to 655,350 Hz). |
| `audioChannelsDuplicated` | no | Mono audio was duplicated into stereo. |
| `audioChannelsMixed` | yes | Stereo audio was mixed down to mono. |
| `audioBitDepthReduced` | yes | Audio samples were rounded to a narrower sample format, or lossless float samples to integers, without dither. Any samples beyond full scale were clipped. |
| `audioTagsDropped` | yes | Tag fields the target cannot store were left out; `columns` lists them (title, artist, album, album artist, track, disc, year, genre, comment, cover art) and `count` is how many. Tags outside these ten fields, such as composer or lyrics, are not carried and not counted, so `--fail-on-loss` does not refuse them; see [Metadata](formats/audio.md#metadata). |
| `audioGenerationLoss` | yes | A lossy source was written to a lossy target. No registered audio route produces it; its desktop notice is ready. |
| `audioLossyEncode` | yes | A lossless source was written to a lossy target. No registered audio route produces it. |
| `audioFramesSkipped` | yes | A decoder skipped or silenced damaged frames of the source. Only the MP3 decoder reports them. `count` is how many. The output keeps its length, and a damaged frame decodes as silence, with one exception: a song joined after the first one that cannot go into the same output is left out ([MP3 input](formats/audio.md#mp3-input)). [Known only after decoding](#losses-found-while-converting). |
| `audioEndMissing` | yes | An Ogg Vorbis file stops between two pages, before the page that marks the end of its stream, so the end of the audio is missing. The output holds the audio up to there. [Known only after decoding](#losses-found-while-converting). |
| `audioSpeakersMoved` | yes | The source names speakers other than the default for its channel count, such as 6.0 or 5.1 with side speakers, and the output (AIFF, AU, CAF or M4A) does not name them, so a player uses its default speakers. See [audio formats](formats/audio.md#notes). |

### Video

| Kind | Loss | Meaning |
|---|---|---|
| `videoStreamsDropped` | yes | A video remux left out the streams other than the one video and one audio stream copied (the first of each unless `--video-stream` or `--audio-stream` chose others); `count` is how many. |
| `videoChaptersDropped` | yes | Chapters the target container cannot store were left out; `count` is how many. |
| `videoMetadataDropped` | yes | Global metadata fields the target container cannot store were left out; `count` is how many. |
| `videoStreamDamage` | yes | A transport or program stream was damaged: lost continuity counters, damaged packets, timestamp discontinuities, frames before the first keyframe and program map changes were skipped or re-timed; `count` is the total. [Known only after the whole file is read](#losses-found-while-converting). |
| `videoBrandFound` | no | The input's extension names a different container than its `ftyp` brand (or EBML DocType) does, so it was read by its content; `key` is the container found. |
| `videoAudioCopied` | no | A video-to-audio run copied the chosen audio stream's packets into the output unchanged; `key` is the codec. |
| `videoAudioReencoded` | no | A video-to-audio run decoded the chosen audio stream and encoded it again through the audio converter; `key` is the codec. |

### Archives

| Kind | Loss | Meaning |
|---|---|---|
| `archiveSpecialDropped` | yes | Device, FIFO and socket entries of an archive were left out; `count` is how many. |
| `archiveHardlinksCopied` | yes | Hard links were stored as separate copies of the files they pointed to; `count` is how many. |
| `archiveTimesRounded` | yes | Entry times were rounded down to the precision the target archive holds (two seconds for ZIP). |
| `archiveTimesClamped` | yes | Entry times outside the target's range (1980 to 2107 for ZIP) were moved to its nearest end. |
| `archiveModesDropped` | yes | Unix permissions were left out because the target archive cannot hold them. |
| `archiveOwnersDropped` | yes | Owner and group ids were left out; ZIP does not hold them. |
| `archiveXattrsDropped` | yes | Extended attributes were left out; only TAR keeps them. A one-file output counts each `__MACOSX/` `._*` file it leaves out. |
| `archiveDataAfterEnd` | yes | A TAR file, compressed or not, holds data other than zeros after its end-of-archive marker, such as a second archive joined to the first. Iqleb stops at the first marker, as GNU tar does without `--ignore-zeros`, and leaves the rest out. Zero padding after the marker gives no note. |
| `archiveUdfNotRead` | yes | A disc image holds a UDF file system beside its ISO 9660 one. Only the ISO 9660 files were read, and the UDF side may hold others. |
| `archiveWindowsNames` | no | Entry names Windows cannot create were copied unchanged. |
| `archiveCaseCollisions` | no | Entry names that differ only in letter case were copied unchanged. |
| `archiveGzipMembers` | no | A `.gz` held several joined gzip members and was read as one continuous file, as RFC 1952 defines; `count` is the number of members. |
| `archiveIsoNames` | no | An ISO 9660 image was read with the best name set it holds: Rock Ridge, then Joliet, then plain ISO 9660 names; the note names the set that was used. |
| `comicEntriesIgnored` | yes | A comic archive (`.cbz`, `.cb7`) held entries that are not page images and were left out of the PDF: text files, thumbnails, `Thumbs.db`, `.DS_Store`, `__MACOSX/` and `._*` entries, empty entries, links, and a `ComicInfo.xml` that could not be read; `count` is the number of entries. `--fail-on-loss` refuses the conversion because of it. The command line and `--json` show the engine's English sentence; the desktop app says "{count} extra files left out". See [Comic archives to PDF](formats/archives/formats-and-routes.md#comic-archives-to-pdf). |

### Fonts and 3D models

| Kind | Loss | Meaning |
|---|---|---|
| `fontBlocksDropped` | yes | A font held blocks that the output has no place for. Each block is its own note and `columns` names it. See [Font blocks left out](#font-blocks-left-out). |
| `fontMemberChosen` | no | A font collection (`.ttc`, `.otc`) converted without `--page`: only the first member was written; `count` is the number of members. `--page all` writes every member, and the desktop's “Convert every font” control does the same. See [font formats](formats/fonts.md#collections). |
| `modelFeaturesDropped` | yes | A 3D model route left out something the source held or the target cannot hold: vertex or facet normals, texture coordinates, vertex colors, groups and objects, materials and texture references, header text, and OBJ or PLY statements, properties and elements the reader does not carry. `columns` names the feature and `count` how many. See [3D Model Formats](formats/models.md#notes). |
| `modelRepresentationChanged` | no | A 3D model route changed how exact geometry is stored: polygons triangulated, shared vertices written once per triangle for STL, facet normals computed from the vertex winding for STL, and a zero texture coordinate (OBJ target) or zero normal (OBJ and PLY targets) given to a vertex no face uses. `columns` names the change and `count` how many. See [3D Model Formats](formats/models.md#notes). |

### Add-ons

The text of both notes starts with the name and id of the [add-on](add-ons/README.md), and `key` is the code.

| Kind | Loss | Meaning |
|---|---|---|
| `addonNote` | no | An add-on reported something that is not a loss, with the code `other`. |
| `addonLoss` | yes | An add-on reported that something was not carried, such as `metadata-dropped`. Iqleb cannot check whether an add-on reports every loss. |

## Details of single notes

### One sheet or table chosen

`convert` emits `sheetChosen` for these inputs when neither `--sheet` nor `--table` is given: a workbook, a SQLite database, a GeoPackage, a GPX file, a calendar, an HTML page read as tables and a SAS transport file. Naming a sheet or table, `all`, and an input with only one give no note.

`count` is how many others were not converted, hidden sheets included:

| Input | What counts as another sheet or table |
|---|---|
| `.xlsx`, `.xlsm` | Every other sheet, except one with no values that is among the first 16 others and whose XML is small enough to check (8 MiB each, 16 MiB in all) |
| GeoPackage | Every other feature table |
| GPX | Every other kind (waypoints, routes, tracks); `tracks` and `track_points` count as one |
| Any other input | Every other sheet or table |

The note is a loss because the data in the others is not in the output. To convert with `--fail-on-loss`, choose one or `all`.

### Changed columns

The engine gives each column change one of two classes:

- `typeNormalized` lists type-only changes, and its text starts with `Changed column types:`.
- `valueDetailLost` lists lost values or meaning, and its text starts with `Lost detail in columns:`.

A file with both classes of change has both notes, and so does a nested column whose leaves have both. `--fail-on-loss` refuses either kind, and `errorFields.kinds` names those that apply.

| Change | Input | Kind |
|---|---|---|
| Decimal to text (not listed for a top-level column in XLSX output) | Parquet, Arrow IPC, Avro, ORC | `typeNormalized` |
| Time of day to text; duration or interval to ISO 8601 text; both keep nanoseconds | Parquet, Arrow IPC, Avro | `typeNormalized` |
| `float16` or `float32` to `float64`, exact in binary | Parquet, Arrow IPC, Avro, ORC | `typeNormalized` |
| Fixed-size binary to binary, same bytes | Parquet, Arrow IPC | `typeNormalized` |
| Nested value to JSON text; instants keep nanoseconds and their offset, except in ORC | Parquet, Arrow IPC, ORC, JSON, JSON Lines | `typeNormalized` |
| Time zone dropped, UTC instant kept | Parquet, Arrow IPC, Avro | `valueDetailLost` |
| Digits below a microsecond cut | Parquet, Arrow IPC, Avro, Excel and ODS date cells | `valueDetailLost` |
| Members missing from some objects written as `null` | JSON, JSON Lines | `valueDetailLost` |
| `VARIANT`, `GEOMETRY` or `GEOGRAPHY` annotation dropped, stored bytes kept | Parquet | `valueDetailLost` |
| `INTERVAL` values under an `UNKNOWN` annotation read as nulls | Parquet | `valueDetailLost` |
| Empty group left out | Parquet | `valueDetailLost` |
| Extension type's meaning not applied, stored values kept | Arrow IPC | `valueDetailLost` |

Excel dates outside the date range have their own kind, `serialDatesKept`.

ORC timestamps are read to the microsecond and without their zone before any of these changes, and neither loss adds a note. An ORC nested column listed by `typeNormalized` may therefore have lost both.

#### Decimal columns

A decimal column, wide or ordinary, is listed as `decimal128(p, s) -> text`. `--fail-on-loss` refuses it for CSV, TSV, PSV, delimited text, JSON, JSON Lines, Parquet, Arrow IPC and ODS output, and `inspect` lists the same note.

Only XLSX output adds no note for a top-level decimal column, because its cells are numbers, so `--fail-on-loss` passes. A `decimalPrecision` note appears there when a double would round the value.

A decimal value with more digits than its column's declared precision, which pyarrow and DuckDB print exactly, is written with all its digits as text. That does not remove the `typeNormalized` note.

#### Annotations and extension types

- A Parquet column annotated `VARIANT`, `GEOMETRY` or `GEOGRAPHY` keeps its stored bytes (Variant's binary encoding, or WKB) and loses the annotation. A reader of the output sees a struct of `base64:` text or `base64:` text.
- An Arrow IPC column whose field carries `ARROW:extension:name` metadata, such as `arrow.parquet.variant` or `geoarrow.wkb`, has its stored values converted without the extension's meaning.
- A Parquet column annotated both `INTERVAL` and `UNKNOWN` is listed as read as nulls.

### Map content left out

Any geodata input can raise `geodataDropped`. So can GeoJSON, GPX, KML and KMZ output. [What is counted as dropped](formats/tabular/geodata.md#what-is-counted-as-dropped) has the full rules.

| Input | Content that is counted |
|---|---|
| GeoJSON, GPX, KML, KMZ, Shapefile, GeoPackage | Elevations of a geometry, such as a line, whose vertices do not all carry one |
| GeoJSON, Shapefile, GeoPackage | M values of a geometry whose vertices do not all carry one |
| GeoJSON, GPX, KML, KMZ | A further, different value for an attribute a feature already has |
| GeoJSON | Members with no column: on the `FeatureCollection` beside `features` and `name`, on a feature outside `properties` and on a geometry beside its coordinates or members. A `bbox` and a checked `crs` are not counted |
| GPX | Values on route points other than the elevation; values of the file itself, such as its name; values on track points other than the elevation, when `tracks` is written because no table was named; values without a column, such as the media type of a link |
| KML, KMZ | Styles, overlays, tours, regions and 3D models; network links, except those a KMZ resolves inside its own archive |
| KML, KMZ | Addresses, phone numbers and snippets; descriptions of folders and documents; outer rings and coordinate lists after the first |
| KML, KMZ | Authors, links, track angles, the `when` times of a track, and custom, track or folder data that no column holds |
| KMZ | KML files that no link leads to |
| GeoPackage | [Tables that are not read](formats/tabular/geodata.md#geopackage-content-that-is-left-out), such as raster tile tables, attribute tables and tables absent from `gpkg_contents` |

| Output | Content that is counted |
|---|---|
| GeoJSON, GPX, KML, KMZ | M values |
| GPX, KML, KMZ | Characters XML cannot hold |
| GPX | Rows without a geometry that GPX can hold; column names changed because a GPX element cannot have them; `track` and `segment` values other than their positions |

The command line and `--json` show the note; the desktop app says "{count} map items left out".

### Camera data

`cameraDataNotCarried` appears when the first EXIF directory of the picture has a camera maker or model, a date, the Exif block or the GPS block. A picture whose EXIF holds only an orientation, a resolution or a program name gives no note.

The note is said once per output, with or without `--strip-metadata`, and once for a PDF or an icon made of several pictures. A picture inside a document is copied as it is and gives no such note.

It is not a loss, because Iqleb never carries this data over from a picture and the pixels are the same. See [metadata stripping](formats/images/encoding-and-color.md#metadata-stripping---strip-metadata).

### SVG parts drawn as pictures

PDF cannot draw some parts of an SVG exactly: filters, masks, patterns, gradients with repeating spread or transparent stops, clip paths of several shapes, miter-clip joins and very large coordinates. A `svgRasterisedInPlace` note lists their kinds in `key`: `filter`, `mask`, `pattern`, `gradient`, `clip`, `join`, `range` or `picture`.

When `key` is `picture`, the whole file was drawn as one picture and `count` is 1, because the file was too complex to keep as vector drawing or used a blend mode PDF has no name for.

The note is not a loss: the drawing is complete, and `--fail-on-loss` does not refuse it.

### Content a reader left out

In a `contentLeftOut` note, the name of the construct is shortened, since it can come from the file. A document reader reports the same loss as a `document.diagnostics` entry with the code `unsupported-content`, the reason id `content-left-out` and the params `name` and `count`.

The RTF reader raises it for a `{\*\...}` destination it does not know that stands in the body and holds text or binary data. Destinations known to hold only document settings or bookkeeping are not counted. At most 16 names are listed per file and the rest are counted as `other groups`.

### Font blocks left out

| Source | Target | `columns` value |
|---|---|---|
| A WOFF or WOFF2 with extended metadata or private data | TTF or OTF, which have no place for them | `extended metadata`, `private data` |
| An EOT with root strings, a signature or an EUDC font | Every target | `EOT root strings`, `EOT signature`, `EOT EUDC font` |
| A member of a signed (version 2.0) collection | Every target | `collection signature` |

See [font formats](formats/fonts.md#notes).

### Literal bars in MicroDVD

MicroDVD reserves the vertical bar for line breaks. A `captionTextAsMarkup` loss with `key` set to `MicroDVD-line-break` counts the cues where the writer replaces a literal `|` with `¦`. This is separate from the `MicroDVD` key for text that reads back as a brace tag. A cue can contribute to both counts.

## Numbers and names in note text

In the text of a note or a refusal, a count or limit has thousands separators (`16,385`, `33,000`), and a noun matches its count (`1 integer`, `2 integers`, `1 sheet`). Four messages print the number plain: the Parquet row-group column count, the `10000-row` inference sample, the JSON single-record size, and the `4096 distinct members` limit. The structured `count` and `errorFields` values are always plain integers.

A note that lists columns names at most 12 of them in its text, in file order, each cut to 40 characters with `…`, and ends the list with `and N more` for the rest. The sentence's total (`Rounded 3,000 integers`) and the structured `count` and `columns` stay complete. This bound applies to:

- the integer, decimal, timestamp, non-finite, empty-string, type-change, empty-table, empty-object and blank-header notes;
- the `typeRecovery` note, whose column list and list of `'value' in column 'name'` marker pairs are each capped separately;
- the `uncalculatedFormulas` note;
- the summary of the `missingMarkersAsText` note. The first five columns with missing-value markers get a note of their own, each naming one column, cut to 40 characters.

A column declared with `--column-type` or `--schema-file` gets no `missingMarkersAsText` note and is left out of the `typeRecovery` marker pairs.

## `--fail-on-loss`

`iqleb convert --fail-on-loss` turns a conversion that would produce any loss note into a refusal with the error kind `fidelity-loss`. The check runs before the output is published: after the full conversion has been staged, or earlier when the losses are already known. So:

- an existing destination keeps its bytes and the staging file is removed;
- the source is never touched;
- without the flag, conversions, notes and exit codes are unchanged.

The message names the output and the loss kinds, for example `Refusing to write 'ids.xlsx': the conversion would lose fidelity (decimalPrecision). Nothing was written to that path.` When sheets or tables would be left out (`sheetChosen`), the message also says how many and how to choose one or all.

With `--json` the failed result carries `output`, `errorKind: "fidelity-loss"` and `errorFields.kinds`, a comma-separated list of the loss kinds.

In a batch or fan-out each file is judged on its own: a refused file does not stop the others. A run, also of one file, exits `3` when nothing but such refusals failed, and `1` when any other failure is among them (see [exit codes](cli/execution-and-planning.md#exit-codes)).

### Where the option applies

The flag covers the tabular, image, presentation, audio, video, archive, caption, font, 3D model and [add-on](add-ons/convert.md) paths, including `--to pdf` and `--combine`. The desktop app does not offer the option.

It is refused together with output to standard output (`-o -`, or standard input without `-o`), because standard output cannot be withdrawn once written.

`--dry-run` converts nothing, so with `--fail-on-loss` the plan shows a `fidelity-loss` refusal only for a video or video-to-audio route whose loss shows in the file's header; see [Dry-run plan](cli/execution-and-planning.md#dry-run-plan).

Image `--lossless` guarantees are independent: a conversion that `--lossless` accepts produces no loss note and is unchanged by the flag.

### Losses found while converting

An audio, video or PDF to PPTX conversion is refused before anything is written when the losses are known from the plan or from reading the input.

The losses in this table are known only after decoding or after the whole file is read:

| Kind | Known | Effect of `--fail-on-loss` |
|---|---|---|
| `audioFramesSkipped` | After decoding | The staged output is discarded. The `kinds` entry is `audioFramesSkipped: N` |
| `audioEndMissing` | After decoding | The staged output is discarded |
| `gifBytesSkipped` | After decoding | The `kinds` entry is `gifBytesSkipped` |
| `videoStreamDamage` | After the whole file is read | The conversion is refused at the end and the staged output is removed |

### Document conversions

| Conversion | With `--fail-on-loss` |
|---|---|
| Any document to Markdown or DOCX, where Iqleb has the route: PDF, DOCX, Markdown, plain text, HTML, RTF, RTFD, text clipping, ODT, EPUB, FB2, notebook, AsciiDoc, reStructuredText or email | Judged on the document report |
| PDF to PPTX | Judged by its notes |
| A document to any other document output (HTML, EPUB, ODT, plain text), or a PDF to a table or spreadsheet | Refused up front, per input and before anything is converted |

#### Judged on the document report

Iqleb reads the whole input and builds the report the writer would give. Before the destination is written, it refuses the conversion when a `document.diagnostics` entry has the code `fidelity-loss` or `unsupported-content`. The refusal is `fidelity-loss` like every other route, with `errorFields.kinds` listing those codes (for example `unsupported-content`), and the existing destination keeps its bytes.

The codes `external-resource`, `missing-backend` and `unsafe-content` are not loss: they describe what a reader skipped for safety or lacked, and a `severity` of `error` already refuses the conversion without the flag. The policy only judges diagnostics; it does not change which ones a reader or writer emits.

A PDF to DOCX or Markdown conversion always carries a `fidelity-loss` entry, because page geometry becomes reflowed text. Under the flag it is always refused.

#### Refused up front

The message is `--fail-on-loss doesn't apply to document conversions to <format> yet: '<input>' is a <format>.` (for example `'in/d.md' is a Markdown document.`). It is the ordinary option-mismatch failure of every route (single, batch, `--output-dir`, standard input to a file, and `--message all` or `--table all`): exit 1, with the message in `error` under `--json`.

## Notes and refusals by route

The audio, archive, video, font and 3D model routes report their notes with the engine's English sentence on the command line and in `--json`. The desktop app shows each of their kinds as a translated notice in every interface language, with a title and a one-line explanation.

A refusal other than `fidelity-loss` has an error kind of its own:

| Route | Error kind | `errorFields` | Wording |
|---|---|---|---|
| Audio | `audio-refused` | `refusal`, `message` and the values the message was built from (`path` or `output`, the limit and what exceeded it) | [audio formats](formats/audio.md#limits-and-refusals) |
| Archive | `archive-refused` | `refusal`, `message` and the values the message was built from | [Archive Formats](formats/archives/entries-limits-and-testing.md#limits-and-refusals) |
| Video | `video-refused` | `refusal`, `message` | [video formats](formats/video.md#limits-and-refusals) |
| Font | `font-refused` | `refusal`, `message` | [font formats](formats/fonts.md#limits-and-refusals) |
| 3D model | `model-refused` | `refusal`, `message` | [3D Model Formats](formats/models.md#limits-and-refusals) |

`refusal` is a stable name, such as `audio-channel-limit` or `video-codec-not-carried`, and `message` is the English wording. The desktop app gives each error kind, and `fidelity-loss`, its own title and words the refusals in every interface language.

A damaged audio, video, font or 3D model file is `read-failed` instead.

### Audio routes

- The desktop notice for `audioTagsDropped` also lists the tag fields that were left out (see [audio formats](formats/audio.md#notes)).
- The desktop notice does not repeat the numbers of the engine's sentence (the two rates, the sample formats, the codecs); the command line's sentence has them.
- `--fail-on-loss` refuses a loss the plan already holds before anything is decoded or written. It refuses `audioFramesSkipped` and `audioEndMissing` once decoding ends and before the output is published. Both refusals are `fidelity-loss` with the audio loss kinds in `errorFields.kinds`.
- `audio-refused` covers any other refusal, such as a limit, an unsupported rate or channel count, or an option the target cannot hold.
- A damaged, truncated or unsupported audio file, or a FLAC whose MD5 signature disagrees with its samples, is `read-failed`.

### Archive routes

- The desktop notice has a title that carries `count` in the language's plural forms. It appears on every surface that shows notices (the file's preview, the finished conversion and each batch row), and the raw sentence is hidden.
- The notice does not repeat the target format, the time precision, the date range or the ISO name set of the engine's sentence; the command line's sentence has them (see [Archive Formats](formats/archives/entries-limits-and-testing.md#metadata)).
- The desktop app shows `message` for a refusal kind it has no wording for.

### Video routes

- `--fail-on-loss` refuses before anything is written, with `fidelity-loss` and the video kinds in `errorFields.kinds`. The exception is `videoStreamDamage`, which is known only after the whole file is read.
- `video-refused` covers any other refusal, such as a codec the target cannot carry, a limit or an unsupported container. The desktop app says what happened and what to do next, in one sentence for each group of refusals.
- A damaged or truncated video file is `read-failed`.

## Implementation and tests

The `kind` values are the camelCase names of `NoteKind` in `core/src/note.rs`, and `NoteKind::is_loss` implements the Loss column. `core/tests/note_loss_classification.rs` fails when a kind has no row on this page or in the code.
