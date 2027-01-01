# Presentation formats

This page describes how Iqleb reads PowerPoint and OpenDocument presentations: what it keeps, what it refuses, and how it writes PDF pages, images and PowerPoint files.

Iqleb reads a deck into one presentation model that does not depend on the output format. `iqleb inspect` shows the model, and one slide renderer draws it for PDF and images. All routes are beta.

| Input | Extensions | Targets |
|---|---|---|
| PowerPoint presentation | `.pptx`, `.ppsx` (slide show), `.potx` (template) | PDF, PNG and JPG |
| OpenDocument presentation | `.odp` and the flat single-file form `.fodp` | PDF, PNG, JPG and PPTX |

The macro-enabled extensions `.pptm`, `.ppsm` and `.potm` are recognized only to be refused. `formats --json` lists `pptx` with the targets `png`, `jpg` and `pdf`, all beta.

Iqleb writes PPTX from two inputs: [PDF](#converting-pdf-to-powerpoint-beta) and [ODP](#converting-odp-to-pptx-beta). There is no ODP writer.

The [slide rendering contract](../../architecture/slide-rendering.md) lists what the renderer draws. The [presentation rendering decision](../../architecture/decisions/presentation-rendering.md) gives the reasons for this design.

Three sections apply to both inputs: [Inspection](#inspection), [Path geometry](#path-geometry) and [Bitmap fills](#bitmap-fills). On this page, a diagnostic is a remark of the reader or writer about content that it did not keep as authored, and `iqleb inspect` shows those of the reader. A note is what a conversion reports.

## Package and XML safety

A PowerPoint deck goes through the same security checks as a DOCX file, with the same rules for external relationships. Nothing is ever fetched. For OpenDocument decks, see [ODP safety and limits](#odp-safety-and-limits).

### Package checks for a deck

The ZIP package is checked before any part is parsed. The checks cover entry names, entry counts, declared and actual expansion, nested packages and active content. Active content is `vbaProject.bin`, ActiveX, `oleObject*.bin` and executables. A refusal names its code, such as `limit-exceeded`, `unsafe-path`, `active-content` or `malformed`.

These decks are always refused:

- A deck whose main part has a macro-enabled content type (`.pptm`, `.ppsm`, `.potm`) is refused with `active-content`.
- An encrypted or password-protected deck, which is an OLE compound file, is refused with `encrypted`.

### External links in a deck

| External relationship | Result |
|---|---|
| A safe `http`, `https` or `mailto` hyperlink | Kept as a link target |
| Any other hyperlink | The text is kept without the link |
| An attached template | Ignored |
| Any other, such as a remote image, a linked video or sound, or a linked OLE object | The deck is refused with `external-resource` |

### Deck size limits

A deck over one of these limits is refused with `limit-exceeded`.

| Limit | Value |
|---|---|
| Expansion of the package or an entry | 500 times its compressed size, with a floor of 64 MiB |
| One entry | 256 MiB |
| One package | 2 GiB |
| XML depth | 32 |
| XML events in one part | 1,000,000 |
| One XML part | 64 MiB |
| Slides read | 10,000 |
| XML elements in all parts read | 4,000,000 |
| Nested groups | 16 levels |
| Picture bytes kept | 256 MiB |
| Cells added to tables whose rows are shorter than the longest row | 100,000 |
| XML elements in one table style | 2,000 |
| Text copied from styles and relationships into the model | 500 times the file size, at least 64 MiB and at most 256 MiB |

Document type declarations and custom entities in the XML are refused. `iqleb inspect` never keeps picture bytes.

## What is read from a PowerPoint deck

This section describes PPTX input. Where a rule names a diagnostic, the diagnostic carries the slide number. The [PDF and image routes](#notes-of-a-deck-conversion) do not list these diagnostics. Their notes report what the renderer could not draw.

### Deck, masters and slides

| Part | What is kept |
|---|---|
| Deck | Slide order from `sldIdLst`, slide size in EMU, and the title, subject, author, keywords, language and description |
| Theme | Name, the twelve scheme colors, and the major and minor Latin fonts |
| Master | Name, theme and layouts |
| Layout | Name and type |
| Slide | Name, layout, hidden flag (`show="0"`), notes, and whether it has animations or a transition |

Animations and transitions are never read further than their presence. Each is counted per slide, as `animation` and `transition`.

Notes come from the body placeholder of the notes page. When the page has none, the notes come from its plain text boxes, which is how LibreOffice writes them.

Embedded fonts, comments, slide timings and handout masters are not read. Comments on a slide are reported as `comments`.

### Objects on a slide

Each object keeps its id, its name and its frame: absolute bounds in slide EMU, rotation in 60,000ths of a degree, and horizontal and vertical flips. Objects are kept in z-order, back to front.

A shape, picture, graphic frame or group whose `cNvPr` has `hidden="1"` is not read, so it is not drawn.

### Groups

The children of a group are kept in z-order, and their positions are mapped from the coordinate space of the group into slide coordinates.

The `rot`, `flipH` and `flipV` of a group move each child about the center of the group. They are combined with the child's own rotation and flips, through nested groups, so the frame of the group carries none. A group flipped both ways is read as a half turn.

A child can lie on its side, by its own rotation or by that of an inner group. Its angle is then from 45 up to 135 degrees, or from 225 up to 315 degrees. Each outer group scales the height of such a child by the group's width scale, and the width by the group's height scale.

### Shape geometry

These preset shapes are read:

- rectangle, rounded rectangle, ellipse, triangle, right triangle, diamond, parallelogram, trapezoid, pentagon, hexagon, octagon and five-point star;
- four block arrows and the chevron;
- lines and connectors: `line`, `straightConnector1`, and connector shapes without geometry.

Custom geometry (`a:custGeom`) is read as a path. [Path geometry](#path-geometry) gives the supported subset.

Any other preset, and a custom path outside that subset, is kept by name only, with a diagnostic.

### Fills and lines

A shape takes its own fill and line, or the fill and line references of its style.

| Fill | How it is read |
|---|---|
| Solid, or no fill | As authored |
| Gradient | See [gradient fills](#gradient-fills) |
| Pattern (`a:pattFill`) | The line and crossed presets are read as a hatch. See [pattern fills](#pattern-fills) |
| Picture (`a:blipFill` with `a:stretch` or `a:tile`) | Read on a shape and on the background of a slide. See [Bitmap fills](#bitmap-fills) |
| Group fill, or any fill that could not be read | Recorded by kind, with a diagnostic |

A picture fill on the background of a layout or master is recorded by kind, with a diagnostic. A table cell keeps only a solid or gradient fill. Any other fill of a cell is dropped, with a `table cell fill` diagnostic. A table style gives a cell a solid fill only, and any other fill in it is dropped without a diagnostic.

#### Gradient fills

A gradient (`a:gradFill`) is read on a shape, on the background of a slide, layout or master, and on a table cell. A background can also reach it through the theme's `bgFillStyleLst`. The `phClr` color in the theme's gradient is then the color of the reference.

- At most 16 stops (`gsLst`) are kept, sorted by position. A position is from 0 to 100,000. Scheme colors are resolved through the color map of the master.
- One stop is a solid fill. No stop is no fill.
- A linear gradient (`lin`) keeps its angle in 60,000ths of a degree, modulo 360 degrees.
- A path gradient (`path`) is `circle`, `rect` or `shape`. Its `fillToRect` sides are from 0 to 100,000, and the focus is centered when they are absent.

Color transforms on a stop (tint, shade, luminance, alpha) and the `scaled` attribute are not applied. A gradient on a line or in a table style is not read.

#### Pattern fills

These presets are read as a hatch with a fixed spacing of 6 pt:

| Preset | Hatch |
|---|---|
| `horz`, and names that end in `Horz` | Horizontal lines |
| `vert`, and names that end in `Vert` | Vertical lines |
| Names that end in `UpDiag`, such as `ltUpDiag` | Rising diagonal lines |
| Names that end in `DnDiag`, such as `ltDnDiag` | Falling diagonal lines |
| `cross` | Crossed horizontal and vertical lines |
| `diagCross` | Crossed diagonal lines |

The hatch keeps the foreground color, the background color, the angle and the crossing. There is no background color when its alpha is 0. Other presets are recorded by kind, with a diagnostic.

### Slide backgrounds

A slide takes its own background (`p:bg`), else that of its layout, else that of its master. The background is a fill (`bgPr`), or a reference (`bgRef`) to the theme's `bgFillStyleLst` (index 1001 and up) with its color. Solid fills and gradients are read from both, at every level. Hatches are read only from a `bgPr`, and pictures only from the `bgPr` of the slide itself. Other kinds are recorded by kind, with a diagnostic.

### Shapes from the master and layout

The shapes of the master and then of the layout, such as a logo, a banner or footer text, are read into every slide that uses them. They lie under the slide's own shapes and have no id. A slide-number field in them holds the number of that slide, counted from `firstSlideNum`.

These are left out:

- placeholders of the master and layout, also inside groups;
- shapes hidden with `hidden="1"`;
- all shapes of the master and layout, when the slide has `showMasterSp="0"`;
- the shapes of the master only, when the layout has `showMasterSp="0"`.

The repeats of these shapes over all slides are bounded to 4,000,000 units. A unit is one element, or 16 bytes of its text and attributes. Past the bound, the later slides are read without these shapes, and each gets a `master and layout shapes` diagnostic. The PDF and image routes report it in the `slideContentNotDrawn` note, which is a loss.

### Pictures

PNG and JPEG pictures are kept with their alternative text, which comes from the description of the shape.

The crop (`a:srcRect`) is kept in thousandths of a percent. Each side is from 0 to 100,000, and opposite sides must add up to less than 100,000. A negative side is ignored and a larger one is clamped. A crop that leaves no picture is dropped, with a diagnostic.

### Tables

Rows and cells are kept with their paragraphs. Merged cells stay as authored, so every row has as many cells as the grid.

| Property | Rule |
|---|---|
| Spans | `gridSpan` and `rowSpan` of the first cell, clamped to the grid. A span that overlaps an earlier one is dropped. At most 2,048 are kept |
| `hMerge`, `vMerge` | Not read separately, because the first cell defines the span. A merge flag without such a cell adds no span |
| Column widths | `tblGrid`, each 0 to 182,880,000 EMU. A grid whose column count differs from that of the cells is not used |
| Row heights | `h` of `a:tr`, each 0 to 182,880,000 EMU |

#### Table styles

A cell takes its own fill (`tcPr`), else the fill of the table style. A style defined in the deck also gives each cell its text color, bold and italic (`a:tcTxStyle`) and its borders (`a:tcBdr`). The run's own properties win over the text properties of the style.

The parts of a style are applied in this order, and a later one wins: `wholeTbl`, the row and column bands, the last and first column, the last and first row. The flags `firstRow`, `lastRow`, `firstCol`, `lastCol`, `bandRow` and `bandCol` of the table select them.

The reader looks for the style here:

| Style of the table | Result |
|---|---|
| Defined in `ppt/tableStyles.xml` | Read from the deck. At most 256 styles are read and the rest are ignored |
| Medium Style 2 - Accent 1 (`{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}`), not defined in the deck | Built in. This is the PowerPoint default. Its fills are the first accent of the theme and tints of it |
| Any other, not defined in the deck | No style: no fill and no borders, and the renderer draws its default grid |

Other built-in styles are not known to the reader, because no source for their definitions is available offline. A deck that uses one normally carries its definition in `tableStyles.xml`.

A gradient, picture or theme-effect fill of a style, `fillRef`, `cell3D` and the diagonal borders of a style are not read.

#### Table borders

A border side is a line (`a:ln`) or a reference to a theme line (`a:lnRef`). The sides are `left`, `right`, `top`, `bottom`, `insideH` and `insideV`.

- The outer sides of `wholeTbl` apply at the edge of the table, and its inside sides apply between cells. The sides of every other part apply to the cells of that part.
- `lnL`, `lnR`, `lnT` and `lnB` in the `tcPr` of a cell override the style.
- On an edge that two cells share, a line wins over no line, and the wider line wins over the narrower one.
- A width is clamped to 0 to 152,400 EMU. A missing width is 12,700 EMU. So is the width of an `a:lnRef`, because it is not read from the theme.
- A border whose color cannot be resolved is ignored.

A table without any border information is drawn with the renderer's black 0.5 pt grid.

### Inherited positions and styles

Inheritance is resolved when the deck is read.

A placeholder without its own position takes the frame of the matching layout placeholder: the one with the same `idx`, else one of the same class. Without such a placeholder, or when that placeholder has no position either, it takes the frame of the master placeholder of the same class. The classes are title (`title`, `ctrTitle`), body (`body`, `obj`, `subTitle`) and one class for each other placeholder type.

Paragraph and run properties merge in this order, and a later one wins:

1. The text style of the master for the class: title, body or other. For the other style, the default text style of the presentation comes before it.
2. The list style of the master placeholder.
3. The list style of the layout placeholder.
4. The text color of the shape style (`a:fontRef` in `p:style`).
5. The list style of the shape itself.
6. The paragraph.
7. The run.

The text color of the shape style is not used when the shape has a fill or geometry that is not drawn. The font index of `a:fontRef` is not applied.

Theme colors are resolved through the color map of the master. Color transforms such as `lumMod` are not applied, so the base scheme color is recorded. The font names `+mj-*` and `+mn-*` become the major and minor Latin fonts of the theme.

### Text

Text is always stored in logical order, never reversed, so Arabic and Hebrew read as typed.

A run keeps:

- its text, bold, italic, underline and strikethrough. A single or double `strike` is drawn and written as a single line;
- its Latin, East Asian and complex-script fonts, size, solid color and language;
- a hyperlink with a safe target;
- its baseline, in thousandths of a percent of the font size: 30,000 for superscript and -25,000 for subscript. The value is inherited like other run properties and clamped to plus or minus 100,000.

A line break is a run that holds `\n`. A field on a slide, such as a slide number or date, keeps its authored text.

#### Paragraphs

| Property | Rule |
|---|---|
| Outline level | 0 to 8 |
| Left margin, first-line indent | In EMU |
| Direction | `rtl="1"` makes the paragraph right-to-left |
| Alignment | Stored logically, so `algn="r"` in a right-to-left paragraph is start alignment |
| Space before, space after, line spacing | Inherited. Each is a percentage (`spcPct`, thousandths of a percent, at most 13,200,000) or points (`spcPts`, hundredths of a point, at most 158,400). A negative value is ignored |
| Tab stops (`tabLst`) | Position from 0 to 182,880,000 EMU, and left, center, right or decimal alignment. Sorted, at most 32. A negative position is dropped. The list of a paragraph replaces an inherited one |

#### Bullets and numbers

A paragraph has no bullet, a character, or an automatic number scheme with its start. Automatic numbers are counted per level in reading order, so a list item carries the number and marker that the deck shows, such as `1.`, `a)` or `(iv)`.

A paragraph with no text is not a list item. It draws no bullet or number, takes no number and does not restart the numbering around it.

Bullet characters in symbol fonts are converted. The font is `a:buFont` in a PPTX and the font of the list level in an ODP:

| Bullet font | Result |
|---|---|
| Symbol, Wingdings | The Unicode character that the font shows |
| Wingdings 2, Wingdings 3, Webdings | A private-use code |

A list marker that the bundled fonts lack is drawn as a box and counted in the `missingGlyphs` note.

#### Text boxes

| Property | Rule |
|---|---|
| Insets | Left, top, right and bottom, each 0 to 182,880,000 EMU. A negative inset is ignored. The default is that of PowerPoint: 0.1 inch at the sides, 0.05 inch at the top and bottom |
| Vertical anchor | Top, middle or bottom. The default is top |
| Text rotation (`rot`) | Clockwise inside the shape, modulo one turn. The PPTX writer writes it back as `rot` |
| Auto-fit | As authored: unspecified, none, resize the shape, or shrink the text with its font scale and line spacing reduction in thousandths of a percent |

Insets and the anchor are inherited from the master placeholder and then the layout placeholder.

### Unsupported objects

These objects are kept as placeholders at their frame, with one diagnostic per kind and slide:

| Kind | Source |
|---|---|
| `chart` | A chart graphic frame |
| `smartart` | A diagram graphic frame |
| `ole-object` | In a PPTX, an OLE graphic frame with no file behind it. In an ODP, an embedded object that is not a chart |
| `media` | A picture with a video or audio reference |
| `ink` | A content part |
| `3d-model` | An alternate-content block whose choice holds a 3D model |
| `metafile` | An EMF or WMF picture |
| `picture-format` | Any other picture format |
| `other` | An unknown graphic frame, kept with its URI |

A PPTX that embeds an Office file or an `oleObject*.bin` is refused as `active-content`. Only the workbook behind a chart is accepted.

### Implementation of the PPTX reader

The reader is in `core/src/rich_content/pptx/`, and the security checks are in `core/src/document_security/`. The model is `Presentation` in `core/src/rich_content/model/presentation.rs`.

| Content | In the model |
|---|---|
| Master, layout, theme | `SlideMaster`, `SlideLayout`, `Theme`. A slide names its layout as `SlideLayoutRef` |
| Object and frame | `SlideObject` and `ObjectFrame`. The order of `elements` is the z-order |
| Geometry | `ShapeGeometry::Path` for a custom path, `ShapeGeometry::Unsupported` for a geometry kept by name |
| Picture fill | `ShapeFill::Bitmap` |
| Picture crop | `ObjectDetail.crop` |
| Table | `ObjectDetail.table`, a `TableDetail` with `spans`, `cell_fills`, `cell_gradients` and `cell_borders`. An empty fill entry means none |
| Cell borders | One `CellBorders` per cell, with a `ShapeStroke` per side. An empty `cell_borders` means no border information |
| Paragraph | `SlideParagraph`, with `spacing` and `tab_stops` |
| Baseline | `RunDetail.baseline_thousandths` |
| Text box | `TextBody`, with `rotation_60000ths` |
| Unsupported object | `ObjectContent::Unsupported` |

`ModelValidationError::TableLayoutInvalid` refuses border rows that do not match the grid and a border width outside the range. `ModelValidationError::InsetOutOfRange` refuses a text rotation of a full turn or more.

## Printing a deck to PDF (beta)

`iqleb convert deck.pptx --to pdf` (or `-o deck.pdf`) writes one PDF page per slide, in slide order. The same code reads `.ppsx` and `.potx`, and `.odp` and `.fodp` decks convert in the same way. [`pptx-to-pdf`](../beta-routes.md#pptx-to-pdf) lists the limits of this beta route.

Each page is the size of its slide: EMU divided by 12,700 gives points. A 16:9 deck therefore gives pages of 13.333 by 7.5 inches. A deck without a size takes 12,192,000 by 6,858,000 EMU.

The pages come from the slide renderer, so PDF and images share one layout. Progress is reported per slide.

### Text, links and document information

- Text is real text. Font subsets are embedded and a Unicode map is written, so the PDF is searchable and selectable. Arabic and Hebrew extract in logical order.
- A safe `http`, `https` or `mailto` hyperlink on a run becomes a link annotation over the text of the run, on each line that it occupies.
- The deck title and its authors, joined by a comma, fill the PDF title and author. No date or producer is written, so identical input gives identical bytes.

### Gradients in the PDF and the images

A linear gradient is an axial shading. A path gradient is a radial shading from its focus to the farthest corner. The stops are written as a stitched function: the first color fills the area before the first stop, the last color fills the area after the last stop, and two stops at the same position give a hard edge. The image routes draw a `tiny-skia` gradient with the same stops.

### Notes of a deck conversion

`--fail-on-loss` refuses the notes marked as a loss before anything is published.

| Note | Loss | Content |
|---|---|---|
| `slideObjectsUnsupported` | Yes | Unsupported objects, shapes whose geometry is not supported and pictures that cannot be decoded, by kind and slide number. Each is drawn as a labeled gray hatched box at the frame of the object |
| `slideContentNotDrawn` | Yes | Content that is not drawn, as listed in the next section |
| `missingGlyphs` | Yes | Characters that no bundled font covers |
| `slideFontsSubstituted` | No | Each font that was replaced. The renderer uses a fixed table of fonts |
| `hiddenSlidesIncluded` | No | Hidden slides. They are included as authored, and no option leaves them out |

### Content that is not drawn

The `slideContentNotDrawn` note lists these items by slide, except speaker notes, for which it gives the number of slides:

- group fills, and pattern fills other than the hatch presets;
- gradient, hatch and picture fills that could not be read or decoded, and picture backgrounds of a layout or master;
- rectangular and shape-following path gradients, which are drawn circular;
- tab stops that are not left aligned, which are drawn as left aligned;
- bold or italic text for which the bundled fonts have no bold or italic face;
- objects without a frame;
- shapes of the master and layout that are left out past [their bound](#shapes-from-the-master-and-layout);
- a [table cell fill](#fills-and-lines) that is not kept;
- a skew or transform function of an ODP shape that is not applied;
- a picture crop that leaves no picture, which is ignored;
- a part of an ODP bitmap tile that is not reproduced;
- comments on a slide;
- animations, transitions and speaker notes.

A crop, effect, tile flip or tile alignment of a PPTX picture fill that is not reproduced, and a fill of a table style that is not solid, are not in the note.

PDF/A, tagged PDF, animations, transitions and pages of speaker notes are out of scope.

### Limits and options for a deck in PDF

The limits are 5,000 slides, 20,000 objects on a slide, 16 MiB of slide text, the other [limits of the renderer](../../architecture/slide-rendering.md#limits), and the package limits of [Package and XML safety](#package-and-xml-safety). A deck over a limit is refused. Nothing is truncated.

A `--page-size` other than `original`, a `--margin` other than 0 and `--verify` are refused for a deck. After a refusal or a cancellation, the source and an existing destination are as they were.

## Converting slides to images (beta)

`iqleb convert deck.pptx --to png` and `--to jpg` write slides as images. The input can be `.pptx`, `.ppsx`, `.potx`, `.odp` or `.fodp`. The [route notes](../beta-routes.md#pptx-to-png) list the limits of this beta.

The images use the same renderer and layout as the PDF, so both agree in text, bidirectional order and fonts.

### Choosing slides and file names

| Option | Result |
|---|---|
| None | Slide 1 is written. For a deck of more than one slide, a `slideChosen` note gives the slide count |
| `--page N` | Slide N + 1 is written, with the plain output name. `N` counts from 0, as for image frames |
| `--page all` | Every slide is written, as `deck-001.png`, `deck-002.png` and so on |

The slide number in a file name has at least three digits, and more for 1,000 or more slides. The files go next to the input or into `--output-dir`.

`--overwrite` and `--skip-existing` work as in every conversion that writes several files. Without either, one existing slide image stops its whole deck before any slide is written. With `--keep-partial`, the slides whose names are free are written.

### Resolution, color and quality

`--dpi` sets the pixels per inch of slide size, from 36 to 600. The default is 96, which makes a slide of 13.33 by 7.5 inches 1280 by 720 pixels. A slide is never resized to a paper size.

The output is sRGB with the profile embedded. A slide is drawn on opaque white, so a PNG has no alpha and a JPG needs no flattening. `--quality` sets the JPEG quality. `--max-size` is refused for slides.

### Limits, refusals and notes for slide images

| Limit | Value |
|---|---|
| Side of an image | 16,384 pixels |
| Pixels in one slide | 100 million |
| Files in one run | 10,000 |
| Bytes in one run | 32 GiB |

The limits of the renderer apply too. A deck over a limit is refused before any file is written, and the message names the limit. Nothing is shrunk.

The macro-enabled extensions `.pptm`, `.ppsm` and `.potm` share the input format of the reader, so the file pickers list them. The image routes refuse them by name with `active-content`, before a slide is laid out or a file is written.

An image conversion gives the [notes of the PDF route](#notes-of-a-deck-conversion), for each slide that is written. Animations, transitions and speaker notes are never rendered.

### Failed and canceled image runs

A failed or canceled `--page all` run removes the slide images that it wrote, so no partial set is left. Files that existed before the run are never removed. `--keep-partial` keeps the slides already written. Each slide is committed atomically.

### Slide images in the desktop app

For a deck of more than one slide, the control "Convert every slide" writes one image per slide to PNG or JPG. The images are named `deck-001.png`, `deck-002.png` and so on, and are written next to the deck with the numbered-name rule of the other conversions that write several files. Each slide gets a row when it finishes, and Cancel works between slides.

A failed or canceled run removes the images it wrote and shows them as removed slides, unless "Keep the slides already written if the run fails or is cancelled" is ticked.

With "Convert every slide" off, the first slide is written and the `slideChosen` note appears.

### Implementation of the deck routes

The renderer is in `core/src/slide_render/`. The desktop command that writes every slide is `convert_slides`.

## Writing a PowerPoint package

Two routes write `.pptx`: [PDF to PPTX](#converting-pdf-to-powerpoint-beta) and [ODP to PPTX](#converting-odp-to-pptx-beta). Both use the same writer, which turns the presentation model into an Open Packaging Convention package. It is the only way Iqleb produces `.pptx`. A PPTX is not converted to a PPTX.

### Package parts

A package holds:

- `[Content_Types].xml`, the package relationships, and the core and application properties;
- the presentation part;
- one theme, one master and one set of layouts for each master of the model. A model without masters gets a default master with a blank layout;
- one part per slide, with its relationships;
- the PNG and JPEG pictures that the slides use. A picture keeps its original part name when that name is `ppt/media/<name>.png`, `.jpg` or `.jpeg`.

Fonts are referenced by name and never embedded.

### What the writer writes

| Part of the deck | Written |
|---|---|
| Deck | Slide size and metadata |
| Masters | Masters, layouts (name and type) and themes (the twelve scheme colors, and the major and minor Latin fonts) |
| Slide | Name and hidden flag |
| Objects | Objects in z-order, with their id, name and frame (bounds, rotation, flips) |
| Geometry | The 17 preset shapes, [custom paths](#path-geometry) and lines |
| Fill and line | Solid, gradient, hatch and bitmap fills, and lines |
| Paragraphs | Text bodies with paragraphs, levels, margins, bullets, automatic numbering, alignment and direction |
| Runs | Size, bold, italic, underline, strikethrough, Latin, East Asian and complex-script fonts, color, language and an inert link |
| Pictures | Pictures with their alt text and title |
| Tables and groups | Tables and groups |

Colors and sizes are written on each run and shape, as the reader resolved them, so a slide needs no inheritance from the written masters. Master and layout parts hold no placeholders.

A theme that lacks some of the twelve scheme colors is written with the Office defaults for them, so it reads back with all twelve.

### What the writer leaves out

The `document.diagnostics` list in `--json` names each of these by slide:

- speaker notes, animations and transitions;
- charts, SmartArt, OLE objects, media, ink and 3D models;
- metafiles and unreadable pictures;
- group fills, and pattern fills other than the hatch presets;
- gradient, hatch and picture fills that could not be read;
- geometries outside the supported subset, which are written as a rectangle;
- links that are not `http`, `https` or `mailto`.

### Package checks and limits

The same model gives the same bytes: the part order and the ZIP timestamps are fixed, and no creation date is written.

The package is staged privately. Before it is committed, it passes the same package and XML checks as an input deck. Iqleb then reopens it through the PPTX reader, which must find the same number of slides and masters, the same number of objects and pictures on each slide, and no unreadable object. The commit is atomic, so a refusal, an error or a cancellation leaves an existing destination as it was.

Exceeding a limit refuses the write. Nothing is truncated.

| Limit | Value |
|---|---|
| Slides | 5,000 |
| Objects on a slide | 20,000 |
| One part | 64 MiB |
| All parts together | 1 GiB |
| Output | 512 MiB |
| Each side of a slide | 1 to 56 inches |

### PowerPoint writing: implementation and tests

The writer is in `core/src/rich_content/pptx_write/`.

A deck that is read, written and read again reproduces the modeled subset exactly. Writing what was read back reproduces the same package bytes. `core/tests/pptx_write/` checks both on every fixture deck.

## Converting PDF to PowerPoint (beta)

`iqleb convert report.pdf --to pptx` (or `-o report.pptx`) writes one slide per PDF page, in page order. Each slide has the size of its page. The slides hold the positioned text and pictures that the PDF reader also gives to [PDF to DOCX](documents/pdf-conversion.md).

The route is beta. [PDF to PPTX](../beta-routes.md#pdf-to-pptx) lists its known limits.

### Text from a PDF page

Each text line is a text box at its position, in reading order. The font size comes from the line height. The box carries the font of the PDF [by name only](#fonts-and-colors-in-pdf-to-pptx).

Boxes are widened by 25 percent and keep the standard insets, so a substituted font that is wider does not wrap. A right-to-left line keeps its right edge, is marked right to left and is right aligned.

Text stays in logical order and is never reflowed or restyled.

### Side-by-side text on a slide

Text side by side is kept. Columns become separate boxes, read from the left column to the right, each from top to bottom.

On such a page, the boxes of one horizontal block are grouped into columns by the horizontal span of their text. A box that starts inside the span of the previous boxes joins the same column.

A box wider than half the page closes the block before it. A heading across both columns therefore comes first, and a full-width line of text separates one block of columns from the next.

A layout of labels and values is read as a column of labels and then a column of values.

A raised or lowered piece inside a line, such as a superscript, is its own box. The other PDF routes refuse a page with such a piece. They also refuse side-by-side text, unless the page clearly holds [columns of prose](documents/pdf-layout.md#columns).

### Pictures and tables from a PDF page

Each JPEG image that the PDF embeds is a picture at its PDF coordinates, with its flips. The PDF reader omits images in other encodings. A page that has no text and only such images [refuses the PDF](documents/pdf-layout.md#page-fallbacks).

A page that is one picture covering the page, such as a scan, becomes a full-page picture and counts as a fallback page. There is no OCR.

A rectangular grid of text becomes a table at its bounds. Its text is sized from the row height.

### What a PDF to PowerPoint conversion reports

| Report | Content |
|---|---|
| `pdfSlidesPositioned` note | On every conversion. It says that the result reproduces the text and pictures of the pages and recovers no master, layout or editable structure |
| `pdfGraphicsNotReproduced` note (loss) | The number of pages with vector drawings, shadings or other path painting, which are not reproduced |
| `fidelity` in `--json` | `positioned-slides` |
| `document.diagnostics` in `--json` | The images that the reader omitted, and the diagnostics of the writer |

Anything else that the PDF reader does not model is not reproduced either. No region is rasterized, because Iqleb has no supported PDF page renderer.

With `--fail-on-loss`, a PDF that gives the `pdfGraphicsNotReproduced` note is refused before anything is written. Progress is reported per page, then per slide written.

### What PDF to PowerPoint refuses

A refusal or a cancellation leaves the source and an existing destination as they were. The route refuses:

- every PDF that the reader refuses for the other PDF routes too, such as an encrypted, malformed or active PDF. [Side-by-side text](#side-by-side-text-on-a-slide) is the exception;
- pages whose sizes differ from the first page by more than 1 point, because a deck has one slide size and nothing is rescaled;
- a rotated page, because nothing is rotated;
- more than 5,000 pages;
- more than 20,000 objects on a page;
- a page with a side outside 1 to 56 inches;
- `--verify`, `--page-size` and `--margin`, which do not apply to this route.

### Fonts and colors in PDF to PPTX

The reader records the font, the fill color and the style of each piece of text, and the writer puts them on the run. The other PDF routes do not carry these values to their output.

A line that changes font, style or color keeps one box, with one run for each stretch. A line that is reordered for right-to-left text keeps its first font, style and color for the whole line.

#### Font names

Only the name of the font is carried. Nothing is embedded and no font file is read. PowerPoint substitutes a font that it does not have.

The family is made from the `/BaseFont` name. For a Type0 font, this is the font's own `/BaseFont`. The steps are:

1. Remove the six-letter subset prefix (`ABCDEF+`).
2. Cut the name at the first `-` or `,`.
3. Remove a trailing `MT`, then a trailing `PS`.
4. Put a space before each capital that follows a lowercase letter.

So `ABCDEF+Calibri-Bold` becomes `Calibri`, and `TimesNewRomanPS-ItalicMT` becomes `Times New Roman`.

The name keeps only letters, digits, spaces, `.` and `_`, and at most 64 characters, so no control byte or markup reaches the package. When nothing is left of the name, the text has the default font of the deck.

#### Bold and italic

Bold and italic come from two places:

| Style | In the name after the first `-` or `,`, in any letter case | In the `/Flags` of the font descriptor |
|---|---|---|
| Bold | `Bold`, `Black` or `Heavy` | ForceBold (bit 19) |
| Italic | `Italic` or `Oblique` | Italic (bit 7) |

#### Text color

Colors are RGB hex values. The fill color that `g`, `rg`, `k`, `sc` and `scn` set is tracked through `q` and `Q` and through forms. It starts black.

Every value is clamped to 0 to 1 and rounded. No color engine or profile is used:

| Color | Result |
|---|---|
| Gray `v` | `v` on all three channels |
| RGB | The three values |
| CMYK | `R = 255 (1 - C)(1 - K)`, and likewise for G and B |

`cs` selects the color space. `DeviceGray`, `CalGray`, `DeviceRGB`, `CalRGB` and `DeviceCMYK` are read by name. An `ICCBased` space is read by its `/N` of 1, 3 or 4, and the profile itself is not read.

In these cases the color is unset, and the text has the default color of the deck:

- any other space, such as Pattern, Separation, DeviceN, Indexed or Lab;
- an operator with the wrong number of operands, or with more than four;
- an operand that is not a number.

Stroke colors are not read. Text with a rendering mode other than fill still uses the fill color.

### PDF to PowerPoint: what was tested

The package is checked by reopening it through Iqleb's own PPTX reader and by the structure tests in `core/tests/pptx_write/`. The tests of the route are in `core/tests/pdf_to_pptx/`.

The output was not opened in PowerPoint, Keynote or Google Slides, and there is no manual test record for these applications. LibreOffice and python-pptx opened one written deck ([record](../../engineering/deck-interop.md#what-iqleb-writes)). The route was run on Linux only.

## Inspection

`iqleb inspect` takes a PowerPoint or OpenDocument deck. `iqleb inspect deck.pptx` prints:

- the slide count and size, the hidden slides and the slides with notes;
- the masters, layouts and themes;
- the object counts, the right-to-left paragraphs and the fonts used;
- the unsupported objects with their slide numbers;
- a text preview and the diagnostics, under the heading `warnings`.

A note on standard error says that the inspection is beta and read-only.

`inspect --json` has `format` `pptx` or `odp` and `family` `presentation`, and carries the same information under `presentation`:

| Field | Meaning |
|---|---|
| `slides`, `slideWidthEmu`, `slideHeightEmu` | Slide count and authored size |
| `hiddenSlides`, `slidesWithNotes` | Slide numbers, from 1 |
| `masters`, `layouts`, `themes` | Counts |
| `shapes`, `pictures`, `tables`, `groups` | Object counts, including objects inside groups |
| `paragraphs`, `rightToLeftParagraphs`, `characters` | Text counts over slides and tables |
| `fonts` | Every Latin, East Asian and complex-script font name that the runs use after inheritance, sorted. Text in a table gives only its Latin fonts |
| `unsupported` | One entry per kind: `kind`, `count`, `slides` |
| `textPreview` | Up to 2,000 characters of slide text in reading order |
| `diagnostics` | The diagnostics, each with its slide |

### Test decks and golden files

`core/tests/fixtures/pptx/` holds five decks:

- `libreoffice-export.pptx` is a real LibreOffice 24.2 export, made from `libreoffice-source.fodp` with `soffice --headless --convert-to pptx`.
- Four packages are written by hand. They follow the conventions of PowerPoint, Keynote export, Google Slides and a right-to-left slide show. They are not files saved by those applications.

`cli/tests/presentation_inspect/` compares `inspect --json` for each deck with its golden file, `<deck>.inspect.json`. `core/tests/pptx_import/` checks the model and the refusals of hostile packages. The `pptx_inspect` fuzz target drives the same inspection path.

## OpenDocument presentations (beta)

`iqleb convert deck.odp --to pdf|png|jpg|pptx` reads an OpenDocument presentation into the same presentation model as a PPTX, so the slide renderer and the PPTX writer work the same way for both.

The input is an `.odp` package or a `.fodp` file. A `.fodp` is the same document as one XML file, with embedded pictures as base64 in `office:binary-data`.

Converting PPTX to ODP is out of scope.

### ODP pages and masters

| Construct | How it is read |
|---|---|
| Deck | The `draw:page` elements in order. The page size comes from the page layout of the master page (`fo:page-width`, `fo:page-height`), so the orientation is the layout's |
| Document properties | From `meta.xml`: title, subject, author (`meta:initial-creator`, else `dc:creator`), keywords, language and description |
| Page | Name, hidden flag (`presentation:visibility="hidden"` in the page style) and background (the fill of the page style, else the master page's) |
| Speaker notes | The text boxes of the notes page that have the class `notes` |
| Animations | `anim:par` and `anim:seq` are flagged and not read further |
| Transitions | `smil:type`, `presentation:transition-style` and `anim:transitionFilter` are flagged and not read further |
| Header, footer and date | `presentation:header`, `presentation:footer` and a fixed `presentation:date-time` field show the declared text |
| Page number | `text:page-number` shows the page number |
| Groups | The children of `draw:g` in z-order. The frame of the group is the union of its children's frames |

Each `style:master-page` becomes one master with one layout, and each page names its master.

- The shapes of the master page that are not placeholders, such as a logo, a rule or a background object, are drawn first on every page that uses the master.
- The placeholder frames of the master are not drawn. A page placeholder frame without a width and height of its own takes the position and size of the master placeholder with the same `presentation:class`.

### ODP shapes

| Construct | How it is read |
|---|---|
| Frames and text boxes | `draw:frame` with `draw:text-box`: bounds, fill, line, insets, vertical anchor and auto-fit |
| Rectangles and ellipses | `draw:rect` (rounded when it has a corner radius), `draw:ellipse` and `draw:circle` |
| Lines | `draw:line` and `draw:connector`, with flips from the end points |
| Polygons and paths | `draw:polygon` and `draw:polyline` (`draw:points`) and `draw:path` (`svg:d`), each with an `svg:viewBox`, are read as a path. See [Path geometry](#path-geometry) |
| Custom shapes | A `draw:enhanced-geometry` of a preset type becomes that preset. Any other type is read as a path when it carries a supported `draw:enhanced-path` |
| `draw:regular-polygon`, `draw:caption`, `draw:measure`, `draw:control` | Unsupported geometry, with a diagnostic |

The preset types are:

- `rectangle`, `round-rectangle`, `ellipse`, `isosceles-triangle`, `right-triangle`, `diamond`, `parallelogram`, `trapezoid`, `regular-pentagon`, `hexagon`, `octagon` and `star5`;
- the four arrows `right-arrow`, `left-arrow`, `up-arrow` and `down-arrow`, and `chevron`;
- the `ooxml-*` names of the same shapes and of straight lines, which LibreOffice writes for imported PowerPoint shapes.

A custom shape outside this list without a `draw:enhanced-path`, or with a path outside the supported subset, is an unsupported geometry with a diagnostic. The text inside a shape is kept. Mirroring is kept as flips.

Text rotation inside a shape is read from `style:rotation-angle` on the graphic style and from `draw:text-rotate-angle` on `draw:enhanced-geometry`, which wins. OpenDocument angles are counter-clockwise. The model stores them clockwise, modulo one turn.

#### Shape transforms

A `draw:transform` list of `matrix`, `rotate`, `scale`, `skewX`, `skewY` and `translate` is applied from left to right and gives the position, size and rotation. OpenDocument gives these angles in counter-clockwise radians. The model stores them clockwise, in 60,000ths of a degree. A `scale` with one value changes the width only, as in LibreOffice.

For a line, both ends are moved. For any other shape, a skew is not applied. An unknown function and a result without a usable size or position are not applied for any shape. The reader gives a diagnostic that names each of these.

### ODP fills and lines

A fill or line can be solid or none. Fills can also be:

| Fill | How it is read |
|---|---|
| Gradient | `linear`, `axial`, `radial`, `ellipsoid`, `square` and `rectangular`. The start and end intensity darken the colors, and the border holds the start color for that share |
| Hatch | `draw:hatch` with `style` (single, double or triple), `color`, `distance` and `rotation` in tenths of a degree. With `draw:fill-hatch-solid`, `draw:fill-color` gives the background |
| Bitmap | `draw:fill="bitmap"`. See [Bitmap fills](#bitmap-fills) |

The model keeps the angle of a hatch modulo 180 degrees and clamps the spacing to 12,700 to 3,600,000 EMU. It stores double and triple hatches both as crossed, with a second set of lines at 90 degrees.

### ODP pictures

PNG and JPEG pictures are read as embedded media, shared by path. The frame size, the alt text (`svg:title`) and the description (`svg:desc`) are kept. SVG pictures and metafiles (`svm`, `emf`, `wmf`) become `metafile` placeholders, and other formats become `picture-format` placeholders.

The crop (`fo:clip`, with top, right, bottom and left lengths) is kept relative to the natural size of the picture. The natural size is the pixel size divided by the density in the PNG `pHYs` chunk or the JPEG JFIF header, or by 96 dpi when there is none. Negative and `auto` sides count as zero. A crop that leaves no picture is ignored with a `picture crop` diagnostic.

Iqleb never fetches or opens a linked picture, which is a URL, an absolute path or a path outside the package. The picture becomes a `picture-format` placeholder with an `external reference` diagnostic.

### ODP tables

A `table:table` in a frame is read with:

- its rows, header rows and repeated rows and columns. A repeated row in which no cell has a paragraph is left out;
- its cells with their paragraphs. Covered cells are empty cells;
- column widths and row heights from their styles, or the frame divided evenly when a style gives none;
- a solid cell fill, from the cell style or the row's default cell style. Iqleb reads `style:table-cell-properties`, and `loext:graphic-properties` as LibreOffice Impress writes it.

Any other cell fill is not drawn. See [Where ODP diagnostics appear](#where-odp-diagnostics-appear).

A merged cell (`table:number-columns-spanned`, `table:number-rows-spanned`) is one span. The first cell keeps the text and the covered cells stay empty. The renderer draws the span as one cell, and the PPTX writer writes `gridSpan`, `rowSpan`, `hMerge` and `vMerge`. These rules apply to spans:

- a span is clamped to the grid;
- a span that overlaps an earlier one is dropped;
- at most 2,048 spans are kept in a table;
- spans on repeated rows or columns are not read.

### ODP text

Styles are resolved when the file is read. A later style in this order wins:

1. The default graphic style.
2. The presentation style of the master page's placeholder frame with the same `presentation:class`. A slide placeholder without its own style therefore takes the master's fill, line, anchor and padding.
3. The presentation style of the shape, then its graphic style, each with its chain of parent styles.
4. The `draw:text-style-name` of the shape.
5. The paragraph style.
6. The margins of the list level.
7. The span style.

| Level | Properties read |
|---|---|
| Text | Bold, italic, underline, strikethrough, fonts (through `style:font-face` declarations), East Asian and complex-script fonts, size in points (a percentage is relative to the inherited size), color, language, superscript and subscript |
| Paragraph | Alignment, right-to-left direction (`style:writing-mode`), margin, indent, spacing, line height and tab stops |

Alignment is stored logically, so `left` on a right-to-left paragraph is end alignment. Whitespace collapses as OpenDocument defines, and `text:s`, `text:tab` and `text:line-break` expand. A link is kept only when its target is an inert `http`, `https` or `mailto` address.

#### ODP lists

Lists follow the nesting of `text:list` and the level of the list style. A marker is a bullet character, or a number with its format (`1`, `a`, `A`, `i`, `I`), prefix, suffix and start value, counted per level.

| Markup | Effect |
|---|---|
| `text:list-header` item | Has no marker and takes no number |
| List with `text:continue-numbering="true"` | Continues the numbers of the list before it in the same text box |
| List with `text:continue-list` | Continues the numbers of the list with that `xml:id` |
| `text:start-value` on a list item | Restarts the count at that item |

### Path geometry

A path has a width and a height in units of its own path space, and a list of commands: move, line, cubic Bezier and close, with integer points. This model is shared by ODP and PPTX input.

The renderer scales path space to the frame of the object: x by frame width over path width, y by frame height over path height. It draws a path with the same fill, hatch, gradient and stroke code as the presets, for PDF and images.

| Path limit | Value |
|---|---|
| Width and height | 1 to 100,000,000 units each |
| Coordinates | At most 1,000,000,000 in magnitude |
| Commands | 1,024 |
| Points | 2,048. A cubic counts three |

The first command must be a move. A line or cubic needs an open subpath, so after a close a move must start the next one. A path outside these rules is unsupported geometry.

#### Paths in ODP

`svg:viewBox` gives the path space. Its origin is subtracted from every point, and its width and height are rounded to whole units.

| Source | What is read |
|---|---|
| `draw:points` | A list of x,y pairs with at least two points. A polygon closes, a polyline stays open |
| `svg:d` | `M`, `L`, `C`, `Z`, `m`, `l`, `c`, `H`, `h`, `V` and `v` |
| `draw:enhanced-path` | `M`, `L`, `C` and `Z`. `N`, `F` and `S` are accepted and ignored, so fill and stroke suppression is not kept |

An enhanced path is read only when `draw:type` is not a preset type, so the preset paths that LibreOffice writes keep their presets.

These make the path unsupported, and the shape is kept as unsupported geometry:

- arcs, quadratic curves and smooth curves;
- the other enhanced-path commands;
- formula and modifier references (`?f0`, `$0`);
- a value that is not a number;
- a missing view box;
- a path over the limits.

#### Paths read from PPTX

Iqleb reads the first `a:path` of `a:custGeom`. `a:moveTo`, `a:lnTo`, `a:cubicBezTo` and `a:close` map directly. An `a:quadBezTo` is raised to a cubic, with the control points rounded to whole units.

| Not read | Result |
|---|---|
| `a:arcTo`, a guide formula as a coordinate, a missing `w` or `h` or one outside 1 to 100,000,000, a path over the limits | The whole geometry is unsupported (`custom`), with a diagnostic |
| Further `a:path` elements, a path attribute such as `fill="none"`, an `a:rect` text rectangle | The first path is read without them, and no diagnostic is given |

#### Paths written to PPTX

A path becomes an `a:custGeom` with one `a:path` of its width and height. The commands are written as `a:moveTo`, `a:lnTo`, `a:cubicBezTo` and `a:close`, with a text rectangle that covers the shape. The result reads back unchanged.

### Bitmap fills

A bitmap fill draws a picture inside a shape or on a slide background. It has one of two modes:

- stretch: one copy over the box of the frame;
- tile: copies of a given width and height. The grid starts at an offset from the top left corner of the frame and repeats in every direction.

The picture bytes are kept once, however many shapes use the picture.

#### Bitmap fill limits

| Item | Range |
|---|---|
| Picture | Width times height at most 50,000,000 pixels |
| Tile width and height | 12,700 to 182,880,000 EMU (one point to 14,400 points) |
| Tile offset | At most 182,880,000 EMU in magnitude |

The readers clamp a tile into these ranges, and a size of 0 or a negative scale becomes the minimum. A hostile tile value therefore never refuses the deck.

A picture that the reader cannot use is missing, outside the package, not PNG or JPEG, damaged or over the pixel limit. It leaves the fill recorded by kind only (`bitmap` for ODP, `picture` for PPTX), with a diagnostic, and the shape is drawn without a fill.

#### Bitmap fills read from ODP

`draw:fill="bitmap"` names a picture with `draw:fill-image-name`. The name is resolved through `draw:fill-image`, whose `xlink:href` points to a package part. An inline `office:binary-data` fill picture is recorded by kind.

| `style:repeat` | Result |
|---|---|
| `stretch` | Stretch |
| `repeat`, or no attribute (the OpenDocument default) | Tile |
| `no-repeat` (one copy at the natural size) | Recorded by kind, with a diagnostic |

The tile size is `draw:fill-image-width` and `draw:fill-image-height` when they are lengths. Otherwise it is the natural size of the picture: its pixels at its stored density, or at 96 dpi when it has none. The offset is `draw:fill-image-ref-point-x` and `draw:fill-image-ref-point-y`, as a share of the tile.

A size in percent, a reference point other than `top-left` and `draw:tile-repeat-offset` are not reproduced and give a diagnostic.

#### Bitmap fills read from PPTX

An `a:blipFill` on a shape (`p:spPr`) or a slide background (`p:bgPr`) is read when its `r:embed` relationship points to a PNG or JPEG part and it has `a:stretch` or `a:tile`. In a tile, `sx` and `sy` scale the natural size (100,000 is 100 percent), and `tx` and `ty` are the offset in EMU.

- `a:srcRect`, effects inside `a:blip`, a tile `flip` and an `algn` other than `tl` are not reproduced and give a diagnostic.
- A fill with neither `a:stretch` nor `a:tile` is recorded by kind.
- Layout backgrounds, master backgrounds and table cells keep a picture fill by kind only.

#### Bitmap fills written to PPTX

The fill is written as `a:blipFill` with the `r:embed` relationship of the picture. A picture of the same media on the slide shares that relationship and the one `ppt/media` part. A stretch is written as `a:stretch` with `a:fillRect`. A tile is written as `a:tile` with the offset and the scales, which are the tile size over the natural size of the picture.

A picture that is neither PNG nor JPEG is left out with a diagnostic, and the fill is written as no fill.

The tests read a written deck back with Iqleb's own reader. It was not opened in PowerPoint, Keynote or Google Slides.

### Unsupported ODP objects

| Kind | Source |
|---|---|
| `chart` | A `draw:object` whose media type in the manifest is a chart |
| `ole-object` | Any other `draw:object`, and `draw:object-ole` |
| `media` | `draw:plugin` |
| `other` | `draw:applet` and `draw:floating-frame`, kept with the element name |
| `picture-format`, `metafile` | Linked, missing, oversized or unsupported pictures |

Linked and embedded OLE objects are never loaded. Each object in the table becomes a typed placeholder at its frame, with a diagnostic that names the slide. PDF and image output draws the placeholder as a gray labeled box. PPTX output leaves it out and lists it in a `slideObjectsUnsupported` note.

### Where ODP diagnostics appear

PPTX output lists the diagnostics of the reader by slide in its notes. PDF and image output lists what the renderer finds, such as placeholders, geometry and fills that it cannot draw, animations, transitions and speaker notes. It also lists the losses of the reader that are named in [Content that is not drawn](#content-that-is-not-drawn).

### Converting ODP to PPTX (beta)

`iqleb convert deck.odp --to pptx` writes one slide per page, at the size of the page. Text boxes, shapes, pictures, tables and groups stay editable. Iqleb's own PPTX writer produces the file.

These parts are not carried over as they are. Each is listed by slide in a `slideContentNotDrawn` or `slideObjectsUnsupported` note. Both are loss notes, so `--fail-on-loss` refuses the conversion.

- Speaker notes, animations and transitions are not written.
- The [unsupported objects](#unsupported-odp-objects) are not written.
- A geometry outside the supported subset is written as a rectangle.
- A fill that could not be read, and a table cell fill other than a solid one, are not written.
- The other [diagnostics of the reader](#where-odp-diagnostics-appear), such as a skew that was not applied, are listed too.

Each `style:master-page` is written as one default master without its shapes. The decorations of the master page are drawn into each slide instead.

A hatch becomes the nearest `a:pattFill` preset. Its angle snaps to 0, 45, 90 or 135 degrees, its spacing is lost, and a missing background is written as transparent.

See also [`odp-to-pptx`](../beta-routes.md#odp-to-pptx).

### ODP safety and limits

A package goes through the same ZIP checks as an ODT file: entry names, counts, expansion ratio and nested packages. A flat file is bounded by the XML part limit and the XML checks.

| Input | Refusal |
|---|---|
| A `mimetype` entry that is not `application/vnd.oasis.opendocument.presentation` or `application/vnd.oasis.opendocument.presentation-template`, such as another OpenDocument type | `unsupported-content` |
| A flat file saved as UTF-16, because only UTF-8 is read | `unsupported-feature`, with a message that names UTF-16 |
| `Basic/` or `Scripts/` entries | `active-content` |
| `manifest:encryption-data` | `encrypted` |
| A document type declaration or a custom entity | `unsupported-feature` |

Macros and event listeners are never run, and entity expansion is off.

These limits apply to one deck:

| Item | Limit |
|---|---|
| XML of one part | Depth 32 and 1,000,000 events (start tags, end tags, text and so on) |
| Pages read | 10,000. Every output takes at most 5,000 slides |
| Shapes on a page | 5,000. The shapes of the master page count on every page |
| Nested groups | 16 levels |
| One picture | 32 MiB. A larger picture becomes a placeholder |
| Retained pictures | 256 MiB |
| Columns of a table | 256. Empty cells past the limit are dropped, and a cell with text past it refuses the deck |
| Rows of a table | 4,096 |
| Cells of a table | 100,000, counted before short rows are filled |

The memory of repeated table cells has a bound for the whole file. The memory that the reader holds for slide text and shapes counts against the memory share of the conversion. A deck that would pass that share is refused as `limit-exceeded`.

Cancellation is checked between parts, pages and shapes.

### Known gaps

A date field that is not fixed text (`presentation:source="current-date"`) stays empty on purpose, because the output must not depend on the clock.

No export from Google Slides or from OpenOffice before 2.0 was available for testing. The fixtures are LibreOffice Impress 24.x output, converted from the PPTX decks of this repository, and hand-written packages.

### ODP implementation and tests

The reader is in `core/src/rich_content/odp/`. It checks a package with `validate_odf`, as the ODT reader does, which runs the shared ZIP checks of `validate_ooxml`, and reads its entries through `BoundedEntryReader`. The tests are in `core/tests/odp_import/`, and the LibreOffice fixtures are in `core/tests/fixtures/odp/`.

These model types hold the constructs on this page:

| Construct | Type |
|---|---|
| Master page | `SlideMaster` |
| Path | `ShapeGeometry::Path(ShapePath)` |
| Unsupported geometry | `ShapeGeometry::Unsupported`, with the name of the shape (`"custom"` for a PPTX path) |
| Hatch fill | `ShapeFill::Hatch(HatchFill)` |
| Bitmap fill | `ShapeFill::Bitmap(BitmapFill)`, which references a picture in `Presentation.media` by `MediaId` |
| Bitmap mode | `BitmapMode::Stretch`, or `BitmapMode::Tile(BitmapTile)` with `width_emu`, `height_emu`, `offset_x_emu` and `offset_y_emu` |

`Presentation::validate` refuses a model that breaks a limit of paths, or of bitmap fills on a shape or a slide background:

| Error | Cause |
|---|---|
| `ModelValidationError::PathOutOfRange` | A path with too many commands or points, a first command that is not a move, a line or cubic outside an open subpath, or a width, height or coordinate out of range |
| `DanglingMedia` | The media of a bitmap fill is missing |
| `UndecodableMedia` | The bytes are not a picture whose header the image decoder reads, or the picture passes `MAX_BITMAP_PIXELS`. A read that keeps no media leaves the bytes empty, and empty bytes are not checked |
| `BitmapOutOfRange` | A tile width or height outside `MIN_TILE_EXTENT_EMU` to `MAX_TILE_EXTENT_EMU`, or an offset over `MAX_TILE_EXTENT_EMU` in magnitude |
