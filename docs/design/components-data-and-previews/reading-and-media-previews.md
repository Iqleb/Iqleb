# Reading view, stage previews, facts, slide map, and image preview

Part of [Components: data table, previews and fan-out runs](../components-data-and-previews.md). This page covers what the stage shows for a file that is not a table: a document, the tables of a PDF, a slide deck, sound, video, captions, an archive, a font, a 3D model or a picture.

## Reading view

Documents, such as DOCX, ODT, EPUB, Markdown, HTML, plain text and PDF, show a reading view instead of a table. The engine sends at most 80 blocks (`MAX_PREVIEW_BLOCKS`) and 16,000 characters (`MAX_PREVIEW_CHARS`). Pictures do not count toward the 80; at most 16 are sent. Each kind of block has one form:

| Block | Renders as |
|---|---|
| `heading` | `h3` for level 1 down to `h6`, `dir="auto"`, class `reading__h--1` (in `--type-title`) or `reading__h--2`/`--3` (in `--type-section`) |
| `paragraph` | `p[dir=auto]` |
| Consecutive `listItem` | One `ul.reading__list`; each `li` has `data-level` 1 to 4, indented by `--s-lg` per level, with disc, circle, then square markers. The list has room for a marker at both ends, because each `li` has `dir="auto"` |
| `quote` | `blockquote > p`, `--text-secondary`, with a 2px `--border-strong` rule on the inline-start side |
| Consecutive `code` | One `pre[dir=ltr] > code`, joined by line breaks, in `--type-mono` with a 1px `--border` edge; a long line wraps |
| Consecutive `tableRow` | One `div.reading__table > table`, cells split on tabs, in `--type-meta` with 1px `--border` cell edges. A table wider than the text scrolls sideways, and only then its box is a Tab stop with the name "Table" |
| `imagePage` | Consecutive pages fold into one `p.reading__scanned` line: "Page 2 is a scanned image", "Pages 2–3 are scanned images" |
| `image` with words | A picture row, `p.reading__picture`: a placeholder box `span.reading__picbox` filled `--v8-fill` that holds the hidden word "Picture" and the engine's alternative text in `span[dir=auto]`. No picture is drawn. An `image` block without words adds no row |

With no blocks the view shows the plain text in `p.reading__plain` (`white-space: pre-wrap`). With neither it renders nothing.

### Page labels

When the blocks span more than one page, each page starts with a `p.reading__page` label ("Page 1") in `--type-caption` and `--text-tertiary`. A scanned page has its scanned line instead. A single-page file gets no labels.

A 1px `--border` rule runs from the words of the label to the end of the text. It is the edge of an empty `::after`, so no screen reader says it and contrast themes draw it.

### Layout of the reading view

- The view is `section.document-preview`, a grid with an `--s-sm` gap and no frame.
- Its text starts 28px in, under the name in the header, at every width, with `--s-xs` of room before the scroll bar. Its first line stands level with the header of a table.
- Its one column is at most 72ch of body text wide, so headings, paragraphs and page rules share both edges in either direction. Long words wrap.
- The section takes the height that is left, as a [table](data-table-and-outline.md) does, and scrolls inside it. Its rows are `max-content` high, so a table or a block of code keeps its whole height.

There are no summary figures, because the counts are in the facts line of the header. The document's diagnostics are consequences of the target, so they are in the notice token beside Convert, not here. Background facts follow the section as a panel-level `ul.facts` ([Notices and messages](../components-controls-and-feedback/controls-and-notices.md#notices-and-messages)).

### Marks and caption of a document

Before a conversion the stage adds marks and a caption to the reading view. For the file read back after a conversion it adds neither, and the read-back captions stay.

A mark is `span.kv__mark.reading__mark` at the end of the line it belongs to: the warning icon and words in `--warning-text` on `--v8-warn-bg` with `--radius-control`. It only repeats a notice that is in the notice token:

| Line | Target | Notice that must be present | Mark |
|---|---|---|---|
| Scanned page of a PDF | DOCX and PPTX | `pdf-scanned` | "Stays a picture" |
| Scanned page of a PDF | A table format | `pdf-scanned` | "No tables here" |
| Scanned page of a PDF | Any other | `pdf-scanned` | "Picture left out" |
| Picture row | Plain text | `plain-text` | "Picture left out" |

No other target marks a picture row, because no notice reports a picture loss for it.

The preview is what was read from the source, not a rendering of the target, so the [stage caption](#stage-caption) under it says so:

| Inspection | Caption |
|---|---|
| `previewTruncated` absent or false | "The whole file, as it was read" |
| `previewTruncated`, not a PDF | "The first part of the file, as it was read" |
| `previewTruncated`, a PDF | "The first pages, as they were read" |

## PDF tables

A PDF whose target is a table format shows the tables that were found, in place of the reading view. Every target of the tabular family counts, which includes XLSX, ODS, CSV and TSV. The tables come from the same inspection, so changing the target between a document format and a table format swaps the two views without reading the file again.

- The view is `div.data.factlist.pdftables` with one scroll region, `div.data__scroll[role=region][tabindex=0]` named "Tables of {name}". It scrolls inside itself and does not widen the stage.
- Each table is a `section.pdftables__table` in the engine's order, with a heading line and its first rows.
- The heading line is `h3.pdftables__rule`: the table's name, "Page {page}", "{rows} rows" and "{columns} columns", separated by middle dots. It starts 28px in, under the name of the file and over the first column of the table.
- The name's own direction is on a `<span dir="auto">` inside its item, so the dot after the item stays on the side of the next one in every language.
- The first rows stand under it in the `table.grid` of the [fact list](#fact-list), without a header row. The `h3` names the grid through `aria-labelledby`.
- A table whose `confidence` is `low` ends its heading line with a `span.kv__mark`: the warning icon and "Low confidence".
- The engine lists at most 32 tables, and of each at most 10 rows, 64 columns and 256 characters of a cell. The counts in the heading line are those of the whole table.
- Table names and cells are untrusted and render as [untrusted text](#untrusted-text).

The caption has up to three parts:

1. "Tables found from the layout of each page".
2. "First {n} of {tables} tables", when the PDF has more tables than the list.
3. "first {n} rows of each", when a table holds more rows than are listed.

Without tables the view is the sentence "No tables were found in this PDF" in `p.data__caption.pdftables__none`, and no grid.

## Stage previews

A file that is not a table, a document or a picture shows what the engine reports about it, never a drawing of it. The preview stands in place of the data table, so no family draws a data table without columns. Nothing in a preview is a button, link or field.

The part of the inspection that is present picks the preview:

| Inspection | Preview | Caption |
| --- | --- | --- |
| `presentation` | [Slide map](#slide-map) | "Slides by number: Iqleb doesn’t draw slides before converting", plus "the ones with a warning mark get a grey box" when the target draws slides (a picture format or PDF) and a slide has that mark |
| `video` | [Fact list](#fact-list): Stream, Codec, Detail, Language, Length | "Streams as the file lists them: no frames or waveforms are drawn" |
| `audio` | Fact list: Stream, Codec, Sample rate, Channels, Length. Under it, when `audio.tags` or `audio.coverBytes` is present, [key-value facts](#key-value-facts) named "Tags of {name}" | See [Audio caption](#audio-caption) |
| `subtitle` with `firstCues` | Fact list: Start, End, Text | "First {n} cues, read as {encoding}", or "All {n} cues, read as {encoding}" when `cues` is not larger than the list |
| `archive` with `topLevelEntries` | Fact list: Name, Files, Declared size | "Read from the archive’s list of entries: nothing is unpacked to look" |
| `font`, one font | Key-value facts: Family, Style, Outlines, Glyphs, and Variable when true | "Read from the font’s own tables" |
| `font`, a collection (`memberFonts`) | Fact list: Font, Style, Outlines, Glyphs | "Read from each font’s own tables", after "First {n} of {total} fonts" when the list is cut |
| `model` | Key-value facts: Triangles, Vertices, Groups, Materials, then Kept, Left out and Converted | "No picture: Iqleb doesn’t draw 3D models" |

A caption or archive inspection without its list shows the facts line and no preview.

### Rows of a preview

- Video has one row per `video.streams` entry in file order. Streams are named "Video 1" and "Audio 1" by kind after the 16px icon of that kind, with a file icon for any other. Audio has the one row "Audio 1" with its icon. [Codecs and languages](#codec-and-language-names) are shown by name.
- Every stream row shows the file's length, because the engine reports one length per file.
- Captions show exactly the cues in `firstCues`, which holds at most 10, each with at most 500 characters of text, an italic cue in `i`. Cue times read `h:mm:ss.mmm`.
- An archive has one row per top-level name, at most 64, a folder name ending in "/". A last `tfoot` line says "More entries are not listed" when `topLevelTruncated` is set.
- A font collection lists at most 32 fonts.
- A length under one second has its thousandths too, "0:00.420", here, in the header and in "All 0:00.420 written".
- Kept and Left out of a model list the features it has (vertex normals, texture coordinates, vertex colors, groups, materials), split by what the target keeps. An empty list has no row.
- "Converted: Polygons become triangles" shows only when `polygonsTriangulated` is above zero.

### Audio caption

The caption of an audio file starts with one of these:

- "What {format} keeps: every sample, the sample rate and the channels", when all of these hold: the source is lossless and states a bit depth no larger than the target's `maxBitDepth`, the source is not 32-bit PCM (which can be float) going to a target that holds only integers, no sample rate, channel count or quality is set by hand, and the AU encoding is not µ-law or A-law.
- "The stream as the file lists it: no waveform is drawn" in every other case.

With tags or a cover picture, "Tags, copied as they are" or "Tags {format} can’t hold are left out" follows. A tag row is marked when its field is missing from the target's list of tags. The cover picture is the field "cover art". A field that the app has no word for shows the engine's name with `dir="ltr"`.

### Previews after a conversion

After a conversion the same previews show the read-back of the written file. Kept, Left out, Converted and the tag marks are a forecast, so they are absent there.

| Shown | Caption |
|---|---|
| Written audio or video | "From the new file’s header" |
| Written file of another family | The preview's own caption; a deck has only its first part |
| The original, because the written file could not be read back | "The original, as it was read" |

### Untrusted text

Archive entry, tag, font and language names, cue text, and the names and cells of PDF tables are untrusted. They render as text in `.factlist__text` with `dir="auto"` and `unicode-bidi: isolate`. Entry and font names and tag values also pass through `displayName`. Codec names and clock times are `span[dir="ltr"]`, and stream names are `bdi`. A codec shown by a translated word, and the codec of an audio file that states a bit depth, are plain text.

### Codec and language names

The engine reports a stream's codec and language as the container writes them. The app turns them into words wherever a stream is shown: the stream list, the outline of Inspect, the video plan and the stream options.

| Codec as reported | Shown as |
|---|---|
| A known container code | Its usual name: `S_TEXT/UTF8` is SubRip, `A_TRUEHD` is Dolby TrueHD |
| A stream the engine could not name (`unreadable`, `none`, `attachment`) | The translated word |
| A description of the content (`private data`, `text subtitles`, `interactive graphics`, `stream type 0x05`, `MPEG-4 object 0x6D`) | The translated word |
| A codec with "(compressed or encrypted)" or "with several sample descriptions" | Its name with the translated note |
| A code that is not in the table | The code as it is, with `dir="ltr"`, because a guessed name would be worse |

A language comes from `Intl.DisplayNames` in the interface language, with a capital first letter ("eng" is English, Inglés, Anglais). A code nobody can name, such as `qaa`, stays as the file has it.

### Facts line of the header

The facts line has one order for every family: format name, the main count or length, size on disk, then the rest. A fact the inspection does not hold is left out, and only a table states a column count.

| Family | Main count or length | Rest |
| --- | --- | --- |
| Table | "10 rows" | "3 columns" |
| Deck | "24 slides" | "16:9", "4:3" or "16:10" when the slide size reduces to it exactly |
| Video | "38:31" | "1 video stream", "2 audio streams" |
| Audio | "1:05" | "PCM 24-bit", "48 kHz", then "Stereo", "Mono" or "6 channels" |
| Captions | "486 cues" | "0:00:04 to 0:38:31" |
| Archive | "1,991 files in 46 folders" | "Encrypted" |
| Font | "1,320 glyphs", or "4 fonts" for a collection | family, style |
| 3D model | "212,440 triangles" | |
| PDF | "12 pages" | "5 tables", "2 pictures", "1 scanned page", each only when above zero |
| Other documents | | "1 table", "2 pictures" from `document`, then the encoding of `textReading` when the engine reports one |
| Picture | "4032 × 3024 px" | "Greyscale" for a color type without color, "Has transparency" for one with an alpha channel unless every pixel is known to be opaque, then "4 pages" for a TIFF or "3 frames" for any other picture with more than one |

An RGB color type adds no word. The outline "The picture" keeps the engine's own name in its Colour row.

## Fact list

The list of the stage previews is `div.data.factlist`. It holds the same `div.data__frame`, `div.data__scroll` and `table.grid` as the [data table](data-table-and-outline.md#data-table), so header, row gutter and scrolling look the same. [PDF tables](#pdf-tables) use the `table.grid` alone, once per table.

- The scroll region has `role="region"`, `tabindex="0"` and the name "Preview of {name}".
- The first column is the row number: a `th.data__row` with the hidden header "Row", then `th[scope="row"]` per row.
- The words of the header are labels of Iqleb and not names from the file, so they are `--text-secondary`.
- The table is as wide as its columns: the rule under the header and the ground of a row end with the last one. Only the tables of a PDF take the whole width.
- The columns that hold a number are Files, Declared size, Glyphs, Sample rate and Length. Their cells and their heading have `data-number` and stand at the end edge. The Start and End of a cue are points in time and stay at the start edge.
- A text is at most 320px wide and then wraps, so nothing in a cell is cut. In the last column it stays on one line, and the list scrolls sideways when the line is wider than the stage.
- An optional `tfoot` line in `--type-meta` and `--text-secondary` carries a remark about the list.

## Key-value facts

Key-value facts are `div.kvfacts[role="group"]`, named "Facts about {name}" or "Tags of {name}", holding `dl.kv.kv--big` with one `div` per fact. They start 28px in, under the name in the header.

| Width | Name (`dt`, in `--text-secondary`) | Value (`dd`) |
|---|---|---|
| Default | 140px, wide enough for the longest label in French and Spanish | At most 60ch |
| A window up to 640px wide | 112px | The rest |
| A stage under 360px wide | Above the value | Under its name, so a value beside an open panel keeps the whole line |

A fact the target leaves out has `data-left-out` on its `div` and `span.kv__mark` after the value: the warning icon and the words "Left out" in `--warning-text`. The mark is never color alone.

## Slide map

The slide map is `div.slidemap[role="region"][tabindex="0"]`, named "Slides of {name}", holding `ol.slidemap__grid` with one `li` per slide. A cell is at least 96px wide, filled `--v8-fill`, and shows the slide number in `bdi`. Under it, `small` says what the slide holds, one word to a line and each word once:

| `presentation.unsupported[].kind` | Word | Gray box in a picture or PDF |
| --- | --- | --- |
| `chart`, `smartart` | Chart, SmartArt | yes |
| `ole-object`, `media`, `ink`, `3d-model` | Object, Media, Ink, 3D model | yes |
| `metafile`, `picture-format` | Picture | yes |
| `other`, and a kind without a word | Other object | yes |
| `animation`, `transition` | Animation, Transition | no |

"Hidden" is the last word of a slide in `hiddenSlides`. The outline of Inspect says the same words. A word has to fit one line of a 96px cell in each language, which is why the Arabic word for a 3D model is "ثلاثي الأبعاد" alone.

### Warning marks of a slide

- A slide with a kind that becomes a gray box warns. It has `data-mark="unsupported"`, a 1px `--v8-warn-mark` edge, the warning icon before its number, and a visually hidden "Warning:" before its words.
- An animation or a transition is only left out, so it does not warn.
- `data-mark="hidden"` is a hidden slide that does not warn.
- The words stay `--text-secondary` on every slide, and no mark is color alone.
- In forced colors each cell has a 1px border, and a slide that warns a 3px one.

### Size and long decks

- Every row of a deck has one height, taken from the slide with the most words: 32px and 20px for each word, so 52px when no slide has more than one. 20px is the tallest line of the two scripts.
- The region scrolls by itself. It is as high as its rows or as the space that the header, the caption and the action bar leave, by the rule of the [data table](data-table-and-outline.md), so a caption of two lines stays in view above the bar.
- Above 500 slides only the rows near the view are in the document. The grid keeps the full height through block padding, counted in rows of that height and the 8px gap, and each cell carries `aria-posinset` and `aria-setsize`.
- The column count then comes from the width of the grid, not of the region, whose inline-start padding would count one column too many.

## Stage caption

The stage caption is `p.data__caption.stagecap` under a stage preview, one `span` per item. It renders nothing without items.

- The middle dot is the `::after` of every item but the last, so a wrapped line never starts with it.
- The `p` has `role="none"` and each `span` `role="paragraph"`, so every item is read on its own.
- Under a table it starts at the first column. Under a picture, a text and pages on paper it starts at their edge, 28px in, under the name of the file. The caption of a file read back starts there too.

## Image preview

A picture shows `div.image-preview.picpair` in place of a table, with one or two `figure.picpair__fig` that each hold a thumbnail.

| State | Figures | Caption |
|---|---|---|
| Ready, converting | The original, with no figcaption | "The file as it is", "{w} × {h} px" |
| Done, the written file read back | "The original" and "The result" side by side (`data-count="2"`), each `figcaption` holding the title in `b` and "{format} · {size}"; the result is drawn from the written file | "The picture as {format} holds it", the read-back size in pixels |
| Done, the read-back failed | The original, with no figcaption | The line "The original, as it was read" |

The two figures share the width in two columns, and stack when the stage is narrower than 640px (`@container stage`). In Arabic the original is on the right.

### Choosing a view of the result

With Inspect open on the done face, and only when the result was read back, the view bar holds a [segmented](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) choice named "View" with "Result", "Original" and "Side by side". It starts on "Side by side" and decides which figures are drawn. "Original" alone brings back the caption "The file as it is". Before a conversion there is no choice, because no result exists to show.

### Thumbnails

The `image_thumbnail` command returns PNG bytes of at most 512px on the long side, of one `frame` when a caller names one. They are decoded with `createImageBitmap` and painted on a `canvas` at the bitmap's size ([section 13](../csp-selectors-and-guards.md#13-csp-and-assets) explains why not an `img`). The thumbnail is never presented as the full picture, so the stage offers no "Fit" and no "100%".

- The canvas has `role="img"` and the name "Preview of {name}", and stays `hidden` until it is painted.
- It has a 1px `--border` edge and `--radius-control`, over a checkered box of 8px squares in `--v8-fill`, so a transparent area reads as transparent.
- If the command or the decoding fails, a `p.muted` reads "No preview for this image", and the facts line of the header still gives the size. [Pages on paper](pdf-options-and-batches.md#pages-on-paper) show no such line.
- Requests go through one queue of four. A request whose thumbnail is unmounted before its turn is dropped.

### Size of the picture

A picture shows at its own size. It shrinks to fit its column and the height that the header, the caption and the action bar leave, like a table, and keeps its aspect ratio. The picture has at least 9rem, and two that stand one above the other share 22rem.

That height comes from the layout alone (`flex: 1 1 9rem`), never from `--dock-h`. A picture that follows the height of the bar can swing without end, because the scroll bar it brings makes the bar wrap.

## Implementation

| Part | Source |
|---|---|
| Reading view | `DocumentPreview` (`src/components/stage/DocumentPreview.tsx`), which takes `previewBlocks` and the plain text; `readingItems` (`src/preview.ts`) |
| Marks and caption of a document | `DocumentStage` (`src/components/stage/DocumentStage.tsx`), rendered by `FilePanel`; `stageMarks` (`src/stageMarks.ts`) decides a mark from the inspection, the target and the notices of `beforeConvert` |
| PDF tables | `PdfTables` (`src/components/stage/PdfTables.tsx`), which draws `firstRows` of `pdf.pdfTables` and compares `pdf.tables` with the list; `isTableTarget` (`src/stageMarks.ts`) |
| Stage previews | `StagePreview` (`src/components/stage/StagePreview.tsx`), rendered by `FilePanel` |
| What a target keeps | `keepsEverySample` and `tagsLeftOut` with `AUDIO_TARGET_KEEPS`, `modelKeeps` with `MODEL_TARGET_KEEPS` (`src/stageFacts.ts`, `src/formats.generated.ts`) |
| Codecs, languages and lengths | `streamCodec` and `languageName` (`src/stageFacts.ts`), `clockText` (`src/state.ts`) |
| Facts line | `metaItems` and `colourWords`, which reads the engine's color type and `image.transparent` (`src/stageFacts.ts`) |
| Fact list | `FactList`, `FactGrid` and `Untrusted` (`src/components/stage/FactList.tsx`); `numbers` names the columns that hold a number |
| Key-value facts | `KeyValueFacts` (`src/components/stage/KeyValueFacts.tsx`) |
| Slide map | `SlideMap` (`src/components/stage/SlideMap.tsx`), `slideMarks` (`src/stageMarks.ts`) |
| Stage caption | `StageCaption` (`src/components/stage/StageCaption.tsx`) |
| Image preview | `PicturePair` (`src/components/stage/PicturePair.tsx`), `PictureViewBar`, `ImageThumbnail` (`src/components/stage/ImagePreview.tsx`), `createRequestQueue` (`src/requestQueue.ts`) |

Two tests need a note:

- `SlideMap.kinds.test.tsx` reads the kinds from the engine, so a new kind fails there until it has a word. Preflight does not run it for a change of the engine alone. The command is in [Architecture notes](../../architecture/notes.md#no-message-is-shown-in-the-engines-words).
- gui-smoke checks that a picture and the bar under it come to rest at widths from 480 to 640px, in steps of 4px.
