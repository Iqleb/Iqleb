# Slide rendering

This page is the contract of the in-process slide renderer: what it draws, what it reports, its limits, and how its fidelity is measured. The reasons for the design are in the [presentation rendering decision](decisions/presentation-rendering.md).

The renderer turns a `Presentation` model into positioned pages. The PPTX and ODP readers fill the model, and two back ends draw the pages:

| Routes | Back end |
|---|---|
| `pptx-to-pdf`, `odp-to-pdf` | PDF pages |
| `pptx-to-png`, `pptx-to-jpg`, `odp-to-png`, `odp-to-jpg` | raster images, one slide per conversion |

A run that converts every slide of a deck to images first lays out the whole deck once, to refuse any limit before output, and then lays out each slide as it converts it. A run that converts one slide lays out only that slide. No route adds a layout path of its own. All six routes are beta at least until [recheck R1](decisions/presentation-rendering.md#rechecks); the [decision](decisions/presentation-rendering.md#decision) gives the conditions for a release and for leaving beta.

## Pipeline

1. `layout(presentation, limits, cancellation)` validates the model, then builds one `ScenePage` per slide, hidden slides included, in slide order. A page is the authored slide size in points (EMU divided by 12,700). A deck without a size takes 12,192,000 by 6,858,000 EMU.
2. A page holds drawing operations in z-order, back to front: filled and stroked paths, gradients, hatches, pictures with a unit-square matrix, tiled pictures, and glyph runs. Rotation and flips are baked into the matrices.
3. `write_pdf` writes the scene as PDF 1.7 on the text stack of the [text layout contract](text-layout-contract.md). `write_pdf_with_progress` does the same and reports the slides written.
4. `rasterise(page, dpi)` draws a slide with `tiny-skia` into opaque RGBA on white.

The PDF has these properties:

- Subset Type 0 fonts and an exact `ToUnicode`.
- Right-to-left runs in `/ReversedChars`.
- Glyphs with no text of their own drawn as outlines.
- A link annotation over each hyperlinked run (`TextOp::link`, with the run's `width`).
- The deck title and authors (`Scene::info`) in the information dictionary.
- Byte-reproducible output.

The raster back end takes glyph outlines from the same bundled fonts, so the back ends agree. DPI is 36 to 600 (default 96). More than 16,384 px per side or 100 Mpx refuses before any pixmap is allocated. Encoding to PNG or JPG is the route's job.

## Drawing

The renderer draws what the model carries.

| Construct | Behavior |
|---|---|
| Shape outlines | the 17 preset geometries of the model at their default adjustments; custom paths (`ShapeGeometry::Path`); lines corner to corner |
| Shape fill and stroke | solid, gradient, hatch and bitmap [fill](#fills); stroke with the authored color and width (default 0.75 pt, black when the color could not be resolved) |
| Frames | rotation about the frame center, horizontal and vertical flips for paths and pictures; text rotates with its shape and is never mirrored |
| Pictures | PNG and JPEG decoded with the image crate's bounded decoder, placed in the frame, flipped and rotated; a magnified picture is drawn without smoothing, as PDF viewers do |
| Picture crop | magnifies the kept part to the frame; the scene's `ImageOp.clip` (the frame) cuts the rest in both back ends (a clip path in the PDF, a mask in the raster) |
| Groups | children in z-order at their absolute frames |
| Hyperlinks | a run with an inert link target keeps it on its placed text; the PDF back end writes one URI annotation per placed run, so a link that wraps has one per line; the raster back end ignores it |
| Backgrounds | a solid, gradient, hatch or bitmap background fills the page behind everything; a kind the reader could not model is not drawn and is reported as `<kind> background` |

The preset geometries are rectangle, rounded rectangle, ellipse, triangle, right triangle, diamond, parallelogram, trapezoid, pentagon, hexagon, octagon, five-point star, four block arrows and chevron.

A `ShapeGeometry::Path` outline is the path's commands scaled from path space to the frame in points, then transformed by the frame matrix like a preset's outline. The `Segment` type carries move, line, cubic and close, so neither back end needs code for custom paths. The fill, hatch clip and gradient clip use the same outline. The path limits are in [Path geometry](../reference/formats/presentations.md#path-geometry).

### Tables

- Column widths are the authored grid widths scaled to the frame width. Columns are equal when the model has no widths.
- A row is at least its authored height scaled to the frame height (`height / rows` when the model has none) and tall enough for its wrapped text.
- Without `TableDetail.cell_borders`, each cell has its fill under a 0.5 pt black border.
- With `TableDetail.cell_borders`, cells have no outline. Each side is one line with its own color and width (a hairline default of 0.5 pt; zero width is not drawn). The lines are drawn after every cell fill, so a neighbor's fill never covers a line.
- A merged cell takes its top and left border from its first cell, its right border from its last column and its bottom border from its last row.

### Text

- Box insets are as authored (default 7.2 pt left and right, 3.6 pt top and bottom). So is the vertical anchor (default top). Both are also inherited from placeholders.
- Paragraphs wrap with UAX #14 breaks and break inside a word, at a grapheme boundary, only when the word cannot fit.
- Bidi is resolved per paragraph from the paragraph direction (`rtl="1"`). Shaping uses `harfrust` and the fallback chain of the layout contract.
- Alignment is start, center or end. Justified text is drawn as start, and the report has no line for it.
- First-line and hanging indents, bullets and numbers come from the model. The marker hangs at margin plus indent.
- A tab advances to the next authored stop, measured from the text area's left edge and left aligned, and after the last stop to the next inch. Other tab alignments are drawn as left and reported as `non-left tab stop`.
- A run with a baseline shift is drawn at two thirds of its size and moved by the baseline share of the full size. The line grows to hold it.
- Underline and strikethrough are drawn.
- Autofit shrinks text as authored (font scale and line spacing reduction).
- Line height is the ascent and descent of the run's primary face. Single spacing from the font metrics is scaled by an authored percentage or set to authored points.
- Space before and space after are as authored; a percentage is of the font size. Space before is not applied to a text box's first paragraph, as in PowerPoint.

### Fonts

Substitution is a fixed table, with no host fonts and no synthetic bold or italic ([decision](decisions/presentation-rendering.md#fonts)):

| Deck font | Drawn with |
|---|---|
| none, Calibri, Calibri Light | Carlito (Regular, Bold, Italic, Bold Italic) |
| Arial, Helvetica | Arimo (four faces) |
| Noto Sans | the fallback chain without a substitution line in the report |
| anything else | the fallback chain: Noto Sans, Noto Sans Arabic, Noto Sans Hebrew (Regular only) |

Characters are drawn with the first face of the chain that covers them. A character no face covers prints a box, maps to U+FFFD in `ToUnicode`, and is counted in the report (CJK is not bundled). Calibri Light is drawn as Carlito Regular. The bundled files and notices are listed in the [layout contract](text-layout-contract.md#bundled-font-files).

## Fills

A solid fill is an ordinary filled path. The other kinds work as follows. Each uses the shape's outline, a preset's or a custom path's alike.

### Gradient fills

A gradient is `ShapeFill::Gradient(GradientFill)`: two to 16 stops with positions 0 to 100,000 in order, and a linear angle (below 360 degrees) or a path kind with a focus rectangle. `ModelValidationError::GradientOutOfRange` refuses anything else on a shape, a slide background or a table cell (`TableDetail.cell_gradients`).

- The builder turns a gradient into one `Op::Shading`: the filled outline in page points, an axial or radial geometry in page points, and the stops as `(offset, color)`. It is emitted before the shape's outline, so the stroke stays on top, and under a table cell's border and text.
- A linear gradient runs along its angle through the center of the frame, as long as the frame's extent along that angle.
- A path gradient is radial around its focus (the center of `fillToRect`) out to the farthest corner. Rectangular and shape-following path gradients are drawn circular and reported as the downgrade `rectangular gradient (drawn circular)`.
- The PDF back end writes a shading dictionary (type 2 or 3, extended both ways) with a stitching function and paints it under the outline as a clip (`W n`, `sh`).
- The raster back end fills the outline with a `tiny-skia` linear or radial gradient with the pad spread.

### Hatch fills

A hatch is `ShapeFill::Hatch(HatchFill)`: the angle (below 180 degrees in tenths), the spacing (12,700 to 3,600,000 EMU), the line color, an optional background color and a crossed flag.

- The builder paints the background as an ordinary filled path, then emits one `Op::Hatch` with the clip outline and the lines in page points.
- The lines are parallel, centered on the frame, long enough to cross it and 0.5 pt wide. A crossed hatch has a second set at 90 degrees.
- There are at most 513 lines per direction. The spacing grows when the frame is large, so a 4,096-point diagonal still gives 513 lines.
- The PDF back end clips with `W n` and strokes the lines. The raster back end strokes them through a mask filled from the outline.

A text body's `rotation_60000ths` is separate from the fill: it turns the body's text matrix about the frame's center on top of the frame rotation.

### Bitmap fills

A bitmap fill is `ShapeFill::Bitmap(BitmapFill)`, with the limits in [Bitmap fills](../reference/formats/presentations.md#bitmap-fills).

- The builder checks that the picture decodes, with the same per-picture cache and pixel limit as a picture object. A picture that does not decode is a downgrade and no fill.
- The fill is emitted under the shape's own stroke, with the shape's outline in page points.
- A stretch is an `Op::Image` whose matrix maps the picture to the frame's box and whose `outline` field holds the clip path. Its `clip`, the rectangular clip matrix of a cropped picture, stays `None`.
- A tile is one `Op::Tiled` with the picture, a matrix mapping the picture to the first tile, and the outline. The repetition is not unrolled, so a one-point tile in a large frame is still one operation.
- The raster back end clips an image through a mask filled from the outline. It fills a tiled outline with a `tiny-skia` pattern shader (repeat spread; nearest sampling when the tile magnifies the picture, bilinear otherwise).
- The PDF back end clips an image with the outline (`W n`). It fills a tiled outline with a tiling pattern (`PatternType 1`, a one-by-one cell holding the image, its matrix the tile matrix flipped to PDF's upward axis). Both cases write one image object per picture.

## The report

`Scene::report` lists what was replaced or not drawn, with 1-based slide numbers. Content that the model carries is never dropped without a line. Content that the readers do not read has none; the decision lists the known cases under [Unsupported objects and policies](decisions/presentation-rendering.md#unsupported-objects-and-policies).

| Field | Meaning |
|---|---|
| `unsupported` | one entry per kind of object that is drawn as a placeholder |
| `downgrades` | one entry per feature that is drawn in a simpler form or not drawn |
| `substitutions` | requested face, bundled face, slides |
| `hidden_slides` | hidden slides, which are rendered |
| `animation_slides`, `transition_slides` | slides with animations or transitions, which are never drawn |
| `slides_with_notes` | count of slides with notes, which are not rendered |
| `missing_glyphs` | count and the first 20 characters with their slide |

The kinds in `unsupported` are `chart`, `smartart`, `ole-object`, `media`, `ink`, `3d-model`, `metafile`, `picture-format`, `other`, `shape <geometry>` (only for `ShapeGeometry::Unsupported`) and `picture-undecodable`. Each object is drawn as a light gray rectangle with a hatch at the object's frame, with the kind as its label. The label is `shape` for `shape <geometry>` and `picture` for `picture-undecodable`. A shape with an unsupported geometry keeps its text.

The features in `downgrades` are:

| Entry | What is drawn |
|---|---|
| `non-left tab stop` | a left-aligned stop |
| `<kind> fill` | no fill; for gradient, hatch, picture and group fills that could not be modeled, and pattern fills other than hatches |
| `bitmap fill (undecodable picture)` | no fill |
| `rectangular gradient (drawn circular)` | a circular gradient |
| `<kind> background` | the white page |
| `<style> text without a <style> face`, where the style is `bold`, `italic` or `bold italic` | the Regular face |
| `object without a frame` | nothing |
| `master and layout shapes` | nothing for the shapes that a slide inherits from its master and layout and that the reader left out because their repeats over the slides pass its bound |

## Limits

Each limit refuses with `RenderError::Limit` before the work it bounds, and the result is never truncated.

| Limit | Value |
|---|---|
| Slides | 5,000 |
| Objects per slide (groups count their children) | 20,000 |
| Characters of slide text | 16,777,216 (16 Mi) |
| Characters in one paragraph | 1,000,000 |
| Shaped glyphs | 8,000,000 |
| Pixels in one picture | 50,000,000 |
| Slide size | 14,400 pt per side |
| Raster | 16,384 px per side, 100 Mpx |
| PDF bytes | 9,999,999,999, the counted sink of the image to PDF writer |

Cancellation is polled per slide, object, paragraph, table row and picture, every 64 operations of a raster page, and before each font subset. It returns `RenderError::Cancelled`.

## Fidelity measurement

The corpus has 41 decks with 54 slides, pinned by SHA-256 in `manifest.json`. Of these, 36 were written with python-pptx 1.0.2 for shapes, text, pictures, tables, right-to-left text, hidden slides and a chart; the other five are shared with the PPTX reader tests. Their license is the project's: all were generated or written for Iqleb.

### References

The references were made once, on a development machine:

1. LibreOffice 24.2.7.2 exported each deck to PDF with hidden slides included. It was the only converter available; PowerPoint and Keynote were not.
2. Poppler `pdftoppm` and PDFium (`pypdfium2` 5.13.0) each rasterized the PDF at 96 DPI.
3. The images were box-filtered to 640 px wide gray and committed (`references/`).

The manifest also carries each reference text line's origin from `pdfplumber`. LibreOffice drew Calibri and Arial with the system Carlito and Liberation Sans, the metric-compatible faces, and used other system faces where the renderer uses Noto, so differences in fallback faces are expected. None of the corpus, the references and the tools ships, and the check needs no reference tool.

### Metrics and thresholds

The results are of 2026-10-27 unless the row gives another date, and were measured on Linux only. Gray differences are on a scale from 0 (black) to 1 (white).

| Metric | Result | Threshold |
|---|---|---|
| Text: the text extracted from the PDF equals the authored text per slide (letters, ignoring white space) | holds on every deck | every deck |
| Pixels: mean absolute gray difference at 640 px, closer of the two references, per slide | 47 supported slides; median 0.005, all 47 within 0.05, worst 0.039 (`fonts`) | at least 90 percent of slides within 0.05 |
| Pixels: share of pixels off by more than 64 of 255 | median 0.005 | median at most 0.08 |
| Text lines: reference line origins within 2 percent of the slide width and height of a drawn run | 89 percent of 155 lines on 2026-10-30 | at least 88 percent |
| Unsupported objects | every placeholder and report line present; slides with one are judged on that alone | every one |
| Determinism | three fresh processes and repeated runs give identical PDF and raster bytes for four decks; every deck repeats its PDF bytes in process | identical |

In the text metric, the semantic PDF reader refuses 15 of the 41 decks as side-by-side text or image-only pages. For those the check compares the drawn glyph runs, which proves the layout and not the PDF text layer.

The pixel results include the drawing of table cell fills, which lowered the difference of `table-wide` from 0.069 to 0.022 and of `table` from 0.061 to 0.015.

### Known misses

The text-line metric does not reach the 95 percent that was its provisional threshold. Drawing authored insets, anchor and spacing raised it from 84 percent of 162 lines to 89 percent of 155. The remaining misses are:

| Deck | Cause |
|---|---|
| `autofit-shrink` | LibreOffice recomputes the shrink instead of using the authored scale; the renderer uses the authored scale |
| `libreoffice-export`, `powerpoint-shaped`, `shape-text` | one or two lines each; the cause is not yet diagnosed (insets, anchor and spacing are read) |
| `rtl-arabic`, `rtl-mixed`, `rtl-bullets` | the reference draws Arabic and Hebrew with another system face, so widths and wrapping differ |
| `fonts` | the reference uses another fallback face for Segoe UI, Cambria and unknown names, with other line heights |

No goldens are stored yet; goldens across systems must stay within the 0.5 mean difference (on the 0 to 255 channel scale) of the [decision](decisions/presentation-rendering.md#fidelity-measurement-plan) once they are produced.

## Implementation

| Part | Location |
|---|---|
| Renderer | `core/src/slide_render/`; its public entry points are `slide_render::layout`, `slide_render::layout_slide`, `Scene::write_pdf`, `Scene::write_pdf_with_progress`, `Scene::raster_size` and `Scene::rasterise` |
| Image routes | `plan_deck_images` in `core/src/deck_image.rs` lays out the whole deck for a run over every slide; `core/src/convert/deck_image.rs` converts one slide through `layout_slide` |
| Corpus, manifest and references | `core/tests/fixtures/deck-render/`, written by `make_corpus.py` and `make_references.py`; the five shared decks are in `core/tests/fixtures/pptx/` |
| Corpus measurements | `core/tests/slide_render/corpus.rs` |
| Determinism across processes | `core/tests/slide_render/determinism.rs` |
