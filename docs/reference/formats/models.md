# 3D model formats

This page describes how Iqleb converts triangle meshes between STL, OBJ and PLY: what each format reads and writes, what a conversion leaves out or changes, the limits, and what was and was not tested.

Iqleb changes the file format only. It does not edit, repair, weld, decimate, rescale or re-orient a mesh, and it uses no network. The [product boundaries](../../architecture/product-boundaries.md) state this rule, and the [3D model family decision](../../architecture/decisions/3d-model-family.md) is the contract of these routes.

## Scope and tier

Every route is a [beta route](../beta-routes.md).

| From | To | Default without `--to` |
|---|---|---|
| `.stl` | `obj`, `ply` | `obj` |
| `.obj` | `stl`, `ply` | `ply` |
| `.ply` | `stl`, `obj` | `obj` |

A model to its own format is not a route. glTF and GLB are not supported yet. STEP, IGES, FBX, 3MF, USD, Collada and `.blend` are not planned.

### Reading STL

Iqleb reads both STL encodings:

- Binary: an 80-byte header, a little-endian triangle count, and 50 bytes per triangle.
- ASCII: `solid` to `endsolid`, one solid per file.

The size of the file decides between them, because the header of a binary file can also start with `solid`:

| File | Result |
|---|---|
| Its size is exactly `84 + 50 × count` | Read as binary |
| It starts with `solid`, its size does not match, and its first 1,024 bytes hold `facet` or `endsolid` | Read as ASCII |
| Any other file of at least 84 bytes | Refused as `model-stl-size` |
| Any other file under 84 bytes (a zero-byte file is refused earlier as `empty-input`) | Fails as damaged (`read-failed`) |

A cut-short or padded binary file of at least 84 bytes therefore gets the size message, even when its header starts with `solid`. There is one exception: if the header starts with `solid` and the first 1,024 bytes happen to hold `facet` or `endsolid`, the file is taken for ASCII and fails with an ASCII message.

A UTF-8 byte order mark before `solid` is skipped. NUL bytes at the end of an ASCII file, which some exporters add as padding, are ignored and are not counted as `data after endsolid`.

#### Text after `endsolid`

A second `solid` is refused, even in capitals, with these rules:

- A capitalized `solid` in the middle of a later line, as in `Exported by Solid Edge`, counts only if a `facet` or another `endsolid` follows.
- On the `endsolid` line, the reader skips the repeated name. It recognizes a second `solid` there, even joined directly to that name, if a `facet` or another `endsolid` follows.

Other lines after `endsolid` are left out and counted as `data after endsolid`.

### Reading OBJ

Iqleb reads `v`, `vt`, `vn`, `f`, `o`, `g`, `usemtl` and `mtllib`. A face corner can be `v`, `v/vt`, `v//vn` or `v/vt/vn`, and indices can be negative. [Polygons](#polygons) are triangulated and counted.

- A UTF-8 byte order mark on the first line is skipped.
- A comment line may hold bytes that are not UTF-8, such as the text of an old Windows program. Any other line that is not UTF-8 refuses the file.
- A backslash at the end of a line is not a continuation. It stays in the line, and the next line is read as its own statement, so a statement split that way is damaged or counted as `unsupported statements`.
- A name (`o`, `g`, `usemtl`, `mtllib`) that holds a control character is dropped and counted as `names with control characters`.

[Multi-file OBJ](#multi-file-obj) describes how the `.mtl` file is found and read.

### Reading PLY

Iqleb reads ASCII, `binary_little_endian` and `binary_big_endian` files, and takes these parts from them:

- the `vertex` and `face` elements
- the vertex properties `x y z`, `nx ny nz` and `red green blue alpha`
- the `vertex_indices` or `vertex_index` list
- the `comment` lines, as [header text](#header-text)

Coordinates, normals and the index list may have any scalar type. Colors must be `uchar` (or its other name `uint8`) and are not converted from another type:

| Color properties in the file | Result |
|---|---|
| `red`, `green` and `blue` as `uchar`, and no `alpha` or an `alpha` of another type | The colors are read, and every vertex gets the alpha 255 |
| One of `red`, `green` and `blue` missing or of another type | No color is read |

Normals are read only when `nx`, `ny` and `nz` are all present. A color or normal property that is not read is counted as `vertex property '<name>'`.

[Polygons](#polygons) are triangulated like OBJ faces. A repeated vertex property is refused, and the error names it. A list property in the vertex element is skipped like any other property. Anything other than white space after the last declared element is not converted and is counted as `data after the last element` (bytes).

### Polygons

An OBJ or PLY face with more than three corners is split into triangles as a fan from one of its corners. The positions of the corners do not change, and every split face is counted as `polygons triangulated`.

The fan starts at the first corner from which no triangle points against the direction of the whole face, apart from what the rounding of single-precision coordinates explains. That is the first corner of the face for every flat, convex polygon, and another corner for many concave ones. Such a fan covers a flat polygon whose outline does not cross itself exactly.

Some concave polygons, such as a U shape, have no such corner. A face with more than 64 corners is tried from its first corner only. When no fan is found, the fan starts at the first corner, can have triangles that overlap or lie outside the outline, and the face is also counted as `concave polygons triangulated inexactly`. Neither count is a loss, so `--fail-on-loss` does not refuse the file. Triangulate such a model in another program before you convert it.

Iqleb does not check whether a polygon is flat. The corners of a polygon that is not flat get the surface that the fan defines.

### Writing STL, OBJ and PLY

| Format | What Iqleb writes |
|---|---|
| STL | Binary, with the facet normal and three vertices of every triangle. The attribute bytes are zero. The header holds the [header text](#header-text). |
| OBJ | `v`, `vt`, `vn`, `o`, `g`, `usemtl` and `f` lines, plus a `mtllib` line and the `.mtl` file when the model carries materials. |
| PLY | `binary_little_endian` 1.0 with `float` coordinates, normals when present, `uchar` colors when present, and a `list uchar int vertex_indices` face list. |

An STL header text that begins with `solid` is written with one space in front, so that Iqleb's own reader does not take the binary file for ASCII. The space reads back as part of the text.

An OBJ range with no object, group or material writes no `o`, `g` or `usemtl` line, because OBJ has no way to clear a name. Its triangles follow whatever name came before.

The output is deterministic: the same input and the same Iqleb version write the same bytes. Numbers in text are written with the shortest text that reads back to the same `f32`.

### Control characters

No text writer emits a control character from a model string, so a model cannot start a new line in an OBJ, a `.mtl` or a PLY header:

- The OBJ and ASCII STL readers drop and count a name that holds a control character.
- A binary STL header that holds one is dropped and counted as `header bytes that are not text`.
- The STL and PLY writers leave out a header line that holds one and count it as `header lines with control characters`.
- The OBJ and `.mtl` writers leave out a name that holds one. The `.mtl` library name after `mtllib` is left out the same way.

## Neutral model

Every conversion goes through one model per file. It holds:

- positions, as `f32` triples as stored
- optional vertex normals, one per vertex
- one optional set of texture coordinates
- optional `RGBA` vertex colors
- optional facet normals (STL only)
- triangles, as three vertex indices
- named object and group ranges of triangles
- one base-color material per range, with an optional texture file name
- the [header text](#header-text)
- the list of what the reader could not hold, with counts

Vertex order is preserved. An OBJ whose texture-coordinate or normal indices differ from its position index needs a vertex for each distinct combination. Iqleb keeps the `v` lines in their order as the first vertices and appends a copy of a position for each additional combination, in the order the faces use them.

Nothing is welded. An STL stores one vertex per triangle corner, so an OBJ or PLY made from an STL has three vertices for every triangle, and an STL made from a mesh with shared vertices repeats them.

### Header text

| Format | Read from | Written to |
|---|---|---|
| Binary STL | The 80-byte header, without the NUL bytes and white space at its end | The 80-byte header |
| ASCII STL | The name after `solid` on the first line | Not written; Iqleb writes binary STL |
| PLY | Each `comment` line, as one line of header text | One `comment` line for each line |
| OBJ | Nothing; comments are skipped | Nothing |

An STL has one header, so the comment lines of a PLY are joined with one space between them. Text after the first 80 bytes is cut off at a character boundary and counted as `header text beyond 80 bytes`.

## Units and axes

Iqleb reads no unit and no up axis from STL, OBJ or PLY and writes none, because none of the layouts it implements has a field for one. That is the reading in the 3D model family decision, not a check against a primary specification of the three formats (see [What was and was not checked](#what-was-and-was-not-checked)).

Nothing is rescaled or re-oriented, and the numbers are written as read, apart from [rounding to single precision](#coordinates-narrowed-to-single-precision). Between these three formats there is therefore nothing to report about units or axes. The report wording "source unit unspecified, target unit metres, no scaling applied" belongs to glTF routes, which do not exist yet.

## Fidelity table

| Code | Meaning |
|---|---|
| K | Kept exactly |
| E | Converted and reported, and exact under the condition in [Polygons](#polygons) |
| D | Dropped with a count |
| C | Computed and reported |
| N | Not applicable |

A `D` or `C` row is reported on every route that hits it, with its count.

| Feature | STL | OBJ | PLY |
|---|---|---|---|
| Triangles | K | K | K |
| [Quads and polygons](#polygons) | N | E (triangulated, counted) | E (triangulated, counted) |
| Shared vertices | Not stored: written once per triangle, reported when the source shared any | K | K |
| Vertex normals | D | K | K |
| Facet normals | K, or C when the source has none | D | D |
| Texture coordinates | D | K | D |
| Vertex colors | D | D | K |
| Groups and objects | D | K | D |
| Materials | D | K by `.mtl` (base color, texture file name) | D |
| [Header text](#header-text) | K (up to 80 bytes) | D | K as `comment` lines |
| Other properties and statements | Listed and dropped with a count | Listed and dropped with a count | Listed and dropped with a count |

The PLY column describes what the writer can hold. No registered route writes colors to a PLY, because PLY to PLY is not a route and OBJ and STL hold none. Only an OBJ source gives a PLY vertex normals.

### Facet normals

When an STL is written from a model that has no facet normals, they are computed: the unit normal of the triangle from its winding, or zero for a degenerate triangle. This is reported as `facet normals computed from vertex winding`. A model whose STL facet normals are all zero is read as having none.

### Shared vertices

Shared vertices written once per triangle are counted over the vertices that a triangle uses.

### Texture coordinates and vertex normals

The model stores one value per vertex. This has two effects when an OBJ is read:

- If every referenced corner carries a `vt` (or a `vn`), a `v` line that no face uses keeps its place with a zero value. This is reported as `unreferenced vertices given zero texture coordinates` or `unreferenced vertices given zero normals` (vertices).
- If one face corner has no `vt` (or no `vn`), the model cannot hold the attribute for the other corners either. All texture coordinates (or vertex normals) are dropped and counted as `texture coordinates` (or `vertex normals`) with the number of `vt` (or `vn`) lines.

The two `unreferenced vertices given zero ...` notes are reported only for a target that keeps the attribute: texture coordinates for OBJ, normals for OBJ and PLY, neither for STL.

Texture coordinates are dropped from PLY because PLY support is limited to vertex and face elements with colors and normals. When a PLY input holds them, they are listed with its other vertex properties.

### OBJ text without model content

OBJ comments, blank lines and the `w` of `v x y z w` carry no model content. The `w` is counted; comments are not.

## Inspection

`inspect` reads the whole model, as a conversion does, and reports it in `--json` as `model`:

| Field | Meaning |
|---|---|
| `triangles` | Triangles after polygons are split. An STL written from the file declares this count. |
| `vertices` | Vertices the model stores. |
| `objects`, `groups` | Distinct `o` names and distinct `g` names; 0 for STL and PLY. |
| `materials` | Distinct materials the faces use. |
| `hasNormals`, `hasTextureCoordinates`, `hasVertexColours` | The model carries one normal, texture coordinate or color per vertex. STL facet normals are not vertex normals. |
| `materialLibrary` | The name on the OBJ's first `mtllib` line; left out when there is none. Inspection does not open the library. |
| `polygonsTriangulated` | Faces with more than three corners that were split. |

The JSON output also carries the family and an empty column list. The text output of `iqleb inspect` is two lines: `format:  <format>`, then `model:   read without error; a model has no columns or rows to list`.

Inspection applies the same limits to the model file as a conversion, and a refused or damaged model fails as it would in a conversion. There is one exception: `inspect` never opens the `.mtl` of an OBJ, so a library that is too long or too large is reported by a conversion and not by `inspect`.

## What a target keeps as data

`iqleb_formats::model_target_keeps(target)` says, for STL, OBJ and PLY, which of these five parts the writer stores: vertex normals, texture coordinates, vertex colors, groups and objects, and materials. They are the `K` and `D` cells of those five rows of the [fidelity table](#fidelity-table).

`cargo xtask gen-frontend-formats` writes the same data to `src/formats.generated.ts` as `MODEL_TARGET_KEEPS`, keyed by the target's token, with the fields `normals`, `textureCoordinates`, `vertexColours`, `groups` and `materials`.

A part marked as not kept is named by a `modelFeaturesDropped` note when the source carries it, and a kept part is not.

## Notes

The routes report through two note kinds. Every note carries the feature in `columns` and the count in `count`. The command line and `--json` carry the English sentence, and the desktop app shows a translated notice in every interface language.

| Note kind | Loss | Sentence | Meaning |
|---|---|---|---|
| `modelFeaturesDropped` | yes | `Left out <feature> (<count>).` | A feature the source held and the output cannot, or that the reader does not carry |
| `modelRepresentationChanged` | no | `Converted: <feature> (<count>).` | Geometry that is stored differently, a facet normal that is computed, or a placeholder for a vertex the file does not describe. Triangulation is exact only under the condition in [Polygons](#polygons). |

`--fail-on-loss` refuses on any `modelFeaturesDropped` note and writes nothing.

### Changed representation

`modelRepresentationChanged` names one of these features:

- `polygons triangulated` (see [Polygons](#polygons))
- `concave polygons triangulated inexactly` (see [Polygons](#polygons))
- `shared vertices written once per triangle`
- `facet normals computed from vertex winding`
- `unreferenced vertices given zero texture coordinates`
- `unreferenced vertices given zero normals`

Every other feature in these notes is named by `modelFeaturesDropped`.

### Features the target cannot hold

| Feature | Count and condition |
|---|---|
| `vertex normals`, `facet normals`, `texture coordinates`, `vertex colours` | See the [fidelity table](#fidelity-table). The OBJ reader also drops [texture coordinates and vertex normals](#texture-coordinates-and-vertex-normals) that not every face corner carries. |
| `groups and objects` | Distinct names |
| `materials` | The materials a face uses |
| `texture references` | The texture references of the materials a face uses |
| `header text lines` | Lines |
| `header text beyond 80 bytes` | Bytes |
| `header lines with control characters` | An STL or PLY target |
| `unreferenced vertices` | An STL target, which writes only the vertices a triangle uses |

### Features the STL reader leaves out

| Feature | Count and condition |
|---|---|
| `header bytes that are not text` | A binary header that is not UTF-8 or holds a control character, or an ASCII `solid` name that holds a control character |
| `data after endsolid` | Lines |
| `attribute bytes` | Triangles with a nonzero attribute |

### Features the OBJ reader leaves out

| Feature | Count and condition |
|---|---|
| `vertex weights` | The `w` of a `v x y z w` line |
| `vertex colours` | A `v` line with six or seven values |
| `line elements`, `point elements`, `smoothing groups`, `unsupported statements` | Not carried by the model |
| `names with control characters` | An `o`, `g`, `usemtl` or `mtllib` name |
| `additional material libraries` | A second `mtllib` statement. One `mtllib` takes the rest of its line as one name, spaces included. |
| `material library with an unsafe name`, `material library that was not found`, `material library that could not be read` | See [Finding the material library](#finding-the-material-library) |
| `material properties` | See the list after this table |
| `texture with an unsafe name` | The texture of a material that a face uses |

`material properties` counts these `.mtl` statements:

- of the materials that a face uses, every statement other than `Kd`, `d` and `map_Kd`
- of the materials that a face uses, a `Kd`, `d` or `map_Kd` statement whose value cannot be used, such as `Kd spectral`, where the value is not a finite number
- every statement that is not UTF-8, except the statements of a material that no face uses; this includes one before the first `newmtl` or after a `newmtl` whose name is not UTF-8

### Features the PLY reader leaves out

| Feature | Count and condition |
|---|---|
| `obj_info lines` | Lines |
| `vertex property '<name>'`, `face property '<name>'`, `element '<name>'` | Properties and elements that the model does not carry |
| `data after the last element` | Bytes |

### Coordinates narrowed to single precision

`coordinates narrowed to single precision` counts coordinates that the stored `f32` changes. It is a `modelFeaturesDropped` note, `Left out coordinates narrowed to single precision (<count>).`, so `--fail-on-loss` refuses such a file. The coordinates themselves are kept, rounded to the nearest `f32`.

| Source | What is counted |
|---|---|
| PLY | The changed values on each `x`, `y` or `z` axis that the file declares with a type other than `float` (or its other name `float32`) |
| OBJ `v` lines and ASCII STL `vertex` lines | Each `x`, `y` or `z` whose number is neither the shortest text of the stored `f32` nor within half a unit of its own last digit of that value |

For text, `0.1` and the nine-digit `0.100000001` do not count. `334567.891`, stored as `334567.9`, and `0.100000003` do.

Normals and texture coordinates are stored as `f32` too, but their rounding is not counted.

## Multi-file OBJ

### Finding the material library

The `.mtl` named by `mtllib` is looked up beside the input file and nowhere else. The conversion goes on in each of these cases, with the material names alone:

| Case | Reported as |
|---|---|
| The name has a directory separator, a drive prefix, a scheme, a control character or a leading dot (which includes `..`). The file is never opened. | `material library with an unsafe name` |
| The file is missing | `material library that was not found` |
| The model comes from standard input. It has no folder, so its library is never opened. | `material library that was not found` |
| The file cannot be read: a name too long for the file system, a link loop, or no permission | `material library that could not be read` |

### Reading the material library

The library is read under the limits in [Limits and refusals](#limits-and-refusals).

- A comment that is not UTF-8 is skipped like any comment.
- A value that the library cannot give leaves the last good value of the material.
- A `map_Kd` file name may contain spaces. A statement with leading options, such as `-s 1 1 1`, takes its last word.
- A texture name that fails the safety rule for `mtllib` names is dropped and counted as `texture with an unsafe name`.

Texture images named in the library are referenced by file name. They are never read, decoded, embedded or fetched.

### Writing the material library

No registered route writes a `.mtl` yet, because STL and PLY hold no materials and an OBJ is not converted to an OBJ. Only the model-level tests exercise this writer. It is meant for glTF routes.

An OBJ output with materials writes `<output name>.mtl` beside the output (`Kd`, `d` and `map_Kd` only) and a matching `mtllib` line. A texture name that fails the safety rule for `mtllib` names is not written.

Each file is written to a temporary name and then renamed. The options decide the order and the treatment of an existing library:

| Options | Behavior |
|---|---|
| Neither `--overwrite` nor `--skip-existing` | An existing library that the conversion would write is refused like an existing OBJ (`output-exists`, with the library in `errorFields.path`), and neither file is written. The library is published first and removed again when the OBJ name turns out to be taken. |
| `--overwrite` | The OBJ is renamed first and then the library, so a failed OBJ rename never touches an existing library. |
| `--skip-existing` | The OBJ is renamed first. An existing library is kept, and the new OBJ is still written. |

An existing `.mtl` beside an OBJ output without materials is not touched and is no collision.

The 3D model family decision says that texture images are copied as sibling files. The writer only references them. Whether to copy them is open until a route writes materials.

## Limits and refusals

Declared sizes are checked against the file size before anything is allocated.

Where a limit below names the memory share, it is the share of the conversion ([conversion memory](tabular/parquet-arrow.md#conversion-memory)). By default it comes from a quarter of the available memory, and `IQLEB_MEMORY_BUDGET_MB` replaces that figure. A larger share raises a limit only up to the fixed value in the table.

A refusal is the error kind `model-refused`, with `errorFields.refusal` (the code in the table) and `errorFields.message`. A cut-short or inconsistent file, such as a face that names a missing vertex, a header that ends early or a bad number, is `read-failed`.

| Limit | Value | Refusal |
|---|---|---|
| Input file | 1 GiB, or a quarter of the memory share when that is smaller | `model-input-bytes` |
| Vertices | 20,000,000, or the memory share divided by four and by 82 bytes when that is smaller. An STL counts three per triangle. An OBJ counts the split vertices and each `vt` and `vn` line. | `model-vertex-count` |
| Triangles | 20,000,000, or the memory share divided by four and by 108 bytes when that is smaller. They are counted after triangulation. A PLY list longer than this is refused before it is read. | `model-face-count` |
| Output file | 4 GiB, or a quarter of the memory share when that is smaller. See [Output size estimate](#output-size-estimate). | `model-output-bytes` |
| Text line (OBJ, ASCII STL, ASCII PLY, `.mtl`) | 64 KiB | `model-line-length` |
| Binary STL | The declared count must make the file exactly `84 + 50 × count` bytes | `model-stl-size` |
| Binary and ASCII PLY element rows and list items | At most what the bytes left in the file can hold | `model-ply-count` |
| PLY header | 65,536 lines, 32 elements, 32 properties per element, names of 64 plain characters | `model-ply-header` |
| Materials, textures | 4,096 and 1,024 | `model-material-count`, `model-texture-count` |
| `.mtl` file | 256 MiB, or a quarter of the memory share when that is smaller. At most one byte more than the limit is read. | `model-sibling-bytes` |
| NaN or infinite coordinates, normals, texture coordinates | Refused with the index, counted from zero | `model-non-finite` |
| More than one solid in an ASCII STL | Refused | `model-stl-multiple-solids` |
| No triangle or polygon: a point cloud, a complete STL with no triangle in it, or an OBJ or PLY without a face. A zero-byte file is refused as `empty-input` instead. | Refused | `model-no-faces` |

Cancellation is checked every 65,536 elements and between the stages of a conversion. A canceled conversion writes nothing.

### Output size estimate

The output size is estimated from the model before anything is written:

| Output | Estimate |
|---|---|
| STL | Exact |
| PLY | The element sizes and a 512-byte allowance for the header |
| OBJ | Every `v`, `vt` and `vn` number is charged 48 bytes, the longest text an `f32` takes (`-0.000…` with no exponent). Every index is charged 10 bytes, and an `o`, `g` and `usemtl` name is charged once per range. |

The OBJ estimate is an upper bound for what the writer emits as far as a test searched. The test finds the longest text of a negated `f32` over every bit pattern up to about 2^-119 and a sample of the rest, and no written line exceeds the charge.

### Memory per vertex and triangle

The 82 bytes per vertex and 108 bytes per triangle are the sizes of the main vectors that an OBJ read holds at once:

- Per vertex: positions, normals and texture coordinates as read and as kept, the pair of texture-coordinate and normal indices that the vertex carries, a flag for whether a face uses it, and one entry of the map from index combinations to copied vertices. The sum also includes four bytes for a vertex color.
- Per triangle: the corner triple, the triangle, the facet normal and one range.

They leave out the growth of the containers and the hash maps, so they are a close estimate and not an upper bound.

The same two sizes apply to the reads of all three formats. This is a deliberate, conservative choice: it cuts what a given memory budget accepts for STL and PLY by roughly 1.7 to 4 times compared with separate sizes for STL and for PLY.

## Fixtures and what was not tested

Real 3D-scanner exports and commercial CAD exports are not tested, and the repository holds no such files. The tool fixtures are shapes modeled for these tests, not files from real work.

### Generated fixtures

`core/tests/fixtures/models/` holds a cube in every encoding, made by `python3 core/tests/fixtures/models/generate.py` (`py -3` on Windows):

- binary and ASCII STL
- OBJ with quads, texture coordinates, normals, two groups, two materials and a separate `.mtl`
- ASCII PLY with normals, colors, a quad, extra vertex and face properties and an extra element
- binary PLY of both byte orders

### Exports from open tools

`core/tests/fixtures/models/tools/` holds a cube exported by three open tools from the Ubuntu 24.04 packages:

| Tool | Files |
|---|---|
| Blender 4.0.2 | An OBJ with quads, normals, texture coordinates, an object and a separate `.mtl` with two materials; a binary PLY with quads, normals and colors; an ASCII STL |
| PrusaSlicer 2.7.2 | A binary STL and a triangle OBJ |
| MeshLab 2020.09 | A binary PLY with normals and colors |

Each file is read and converted to both other formats in a test that checks the geometry, the attributes and the notes. The `README.md` in the folder records the package versions and the exact commands and script.

The folder also holds an L-shaped bracket from OpenSCAD 2021.01 in both STL encodings. [Loads in other programs](#loads-in-other-programs) says where the files made from it were loaded.

### Loads in other programs

The six cube exports give twelve conversions. Every output, written by the `iqleb` command line on 2026-12-16, was loaded headless in two loaders that share no code with Iqleb:

| Output | Blender 4.0.2 (`blender -b`, its OBJ, PLY and STL importers) | Second loader |
|---|---|---|
| STL (4 files) | Loaded: 12 triangles, a 2 × 2 × 2 box | MeshLab `meshlabserver`: 12 faces; PrusaSlicer `--info`: 12 facets, manifold, volume 8 |
| PLY (4 files) | Loaded: 12 triangles, a 2 × 2 × 2 box | MeshLab `meshlabserver`: 12 faces |
| OBJ (4 files) | Loaded: 12 triangles, a 2 × 2 × 2 box | PrusaSlicer `--info`: 12 facets, volume 8; manifold except the two made from an STL, whose 36 unwelded vertices PrusaSlicer's OBJ loader does not merge |

PrusaSlicer is the second loader for OBJ because the OBJ importer of MeshLab 2020.09 aborts with an internal assertion on every OBJ tried, the Blender and PrusaSlicer exports included.

The OBJ and PLY files made from the OpenSCAD bracket, and the STL files made back from one of each, loaded in trimesh 5.2.6 and Assimp 5.3 on 2026-12-24.

No registered route writes an OBJ with materials or a PLY with colors, so neither was loaded. No output was opened in a viewer window.

## Patent record

A recorded primary-source check of the patent position is one of the conditions for leaving beta. This page calls it the patent condition.

OBJ and PLY are registered at beta together with STL while their patent condition is open. This is an accepted risk, not a legal clearance.

- On record: the Library of Congress statements in the table.
- Not on record: any USPTO or Google Patents search result for OBJ or PLY.

A recorded search result closes the open rows. If the risk is no longer accepted, the registration changes. The patent condition is not the only open one: the layout check is open for all three formats, STL included (see [What was and was not checked](#what-was-and-was-not-checked)).

The sources were read on 2026-11-01. On that day `patents.google.com` and `www.loc.gov` answered, while `ppubs.uspto.gov`, `patentcenter.uspto.gov` and `paulbourke.net` did not answer. The Google Patents search endpoint returned a CAPTCHA page (HTTP 503) after one query.

| Format | Patent condition | Record |
|---|---|---|
| STL | Closed | Expired patents and the Library of Congress statement |
| PLY | Not closed from a patent record | The Library of Congress statement, which is secondary |
| OBJ (and MTL) | Not closed | The Library of Congress statement; the license position is only "informal" |

### STL

[Google Patents US5184307A](https://patents.google.com/patent/US5184307A/en), 3D Systems, "Method and apparatus for production of high resolution three-dimensional objects by stereolithography", has priority 1988-04-18, was filed 1989-03-31 and was published 1993-02-02. Its drawings include "the format of the Object.STL file" (FIGS. 39 and 39'), so it is the patent that describes the format. The parent [US5059359A](https://patents.google.com/patent/US5059359A/en) was filed 1988-04-18 and published 1991-10-22.

Both show "Expired - Lifetime", with anticipated expiration 2010-02-02 (US5184307A) and 2008-10-22 (US5059359A). Google says its status is not a legal conclusion.

The Library of Congress format descriptions [fdd000504](https://www.loc.gov/preservation/digital/formats/fdd/fdd000504.shtml), fdd000505 and fdd000506 (last significant update 2025-02-25) say "There are no concerns about patents or licensing associated with the STL format."

The patent condition is recorded as closed for STL.

### PLY

[Library of Congress fdd000501](https://www.loc.gov/preservation/digital/formats/fdd/fdd000501.shtml), last significant update 2025-02-20, draft status "Preliminary", says "There are no concerns about patents or licensing associated with the PLY format."

This is a secondary statement. No USPTO or Google Patents search could be run, so the patent condition is not closed from a patent record for PLY.

### OBJ and MTL

[Library of Congress fdd000507](https://www.loc.gov/preservation/digital/formats/fdd/fdd000507.shtml), last significant update 2025-02-18, says "There was no formal statement by Wavefront Technologies or by any of its succeeding corporate entities that the OBJ format may be used without a license". It adds that the original publication stated the format was published for translating geometry to Wavefront products. It names no patent. For MTL, fdd000508 says "See Wavefront OBJ".

The patent condition is not closed for OBJ and MTL: no patent record was searched, and the license position is only "informal".

## What was and was not checked

The layouts of all three formats are implemented from the ones that the [3D model family decision](../../architecture/decisions/3d-model-family.md) lists. They were not compared with a primary specification, and no primary document was read for them: `paulbourke.net` and the original 3D Systems and Wavefront documents did not answer, and no Stanford PLY document was consulted.

| | STL | OBJ (and MTL) | PLY |
|---|---|---|---|
| Synthetic fixtures, written by `generate.py` in this repository | Yes | Yes | Yes |
| Exports from open tools, read by Iqleb | Blender, PrusaSlicer and OpenSCAD | Blender and PrusaSlicer | Blender and MeshLab |
| Iqleb's output opened in at least two independent loaders, headless | Blender, MeshLab and PrusaSlicer; trimesh and Assimp for the bracket | Blender and PrusaSlicer; trimesh and Assimp for the bracket | Blender and MeshLab; trimesh and Assimp for the bracket |

[Fixtures and what was not tested](#fixtures-and-what-was-not-tested) describes the exports and names the kinds of file that are missing. [Patent record](#patent-record) holds the patent condition of each format.

## Verification

Iqleb's tests read its own outputs back with its own readers, so they cannot see a mistake that a reader and a writer share. The [loads in other programs](#loads-in-other-programs) check the outputs of the tool fixtures once, by hand. Nothing here says that the layouts match the specifications.

The routes leave beta when a primary-source check of the layouts and of the patent condition is recorded and the [beta checklist](../beta-routes.md#graduating-a-route-to-stable) is met. None of the layout checks is done.

## Implementation and tests

The engine is `core/src/model/`. Every parser and writer is in-house pure Rust and adds no dependency.

- The limits are constants in `core/src/model/limits.rs`; the tests use smaller values of the same fields. The 82 and 108 bytes are sums of `size_of`, and the divisor four is `WORKING_COPIES`. In `core/src/model/obj.rs` the index pairs, the flags and the map of copied vertices are `owner`, `claimed` and `split`.
- The `model` object of an inspection is `ModelInspection`. `core/tests/model_formats/inspection_facts.rs` holds the counts for an OBJ with three groups, two materials and a library, and holds `triangles` to the STL the engine writes from it.
- `core/tests/model_formats/target_keeps.rs` converts an OBJ and a PLY that carry the five parts to every other target and holds the table of `model_target_keeps` to the notes.
- `core/tests/model_formats/tool_exports.rs` reads and converts the exports from Blender, PrusaSlicer and MeshLab. `core/tests/model_formats/cad_exports.rs` does the same for the OpenSCAD exports.

### Fuzzing

The `model_decode` fuzz target converts its input to each of the other two formats. A leading selector byte picks the source format.

`core/fuzz/corpus/model_decode/` holds 23 seeds: the fixtures and hostile variants of them, namely a huge declared count, a count off by one, truncations, NaN, two solids, a face before its vertices, a 20,000-corner polygon and an unsafe `mtllib`. This command writes them (`py -3` on Windows):

```sh
python3 core/tests/fixtures/models/generate.py --seeds core/fuzz/corpus/model_decode
```
