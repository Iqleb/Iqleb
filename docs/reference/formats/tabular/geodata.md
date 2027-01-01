# Geodata

This page describes how Iqleb reads GeoJSON, GPX, KML, KMZ, Shapefile and GeoPackage files as tables, how it writes GeoJSON, GPX, KML and KMZ, and what it refuses. Support for these formats is Beta.

Geodata belongs to the tabular family: a feature is a row, and every tabular output works. Nothing is reprojected, simplified, repaired or fetched. The [geodata model decision](../../../architecture/decisions/geodata-model.md) records the design.

## Geodata files (GeoJSON, GPX, KML, KMZ)

### The geometry column

The first column is `geometry`. It holds text in OGC Simple Features WKT, such as `POINT Z (31.2 30.1 12)`, `POLYGON ((...))` or `GEOMETRYCOLLECTION (...)`.

- The supported types are Point, LineString, Polygon, MultiPoint, MultiLineString, MultiPolygon and GeometryCollection. They carry Z, and they carry M where a source position has an M value, such as the fourth element of a GeoJSON position.
- Rings are never closed, re-wound or checked.
- A feature without a geometry holds an empty cell and is counted in the conversion report.
- Parquet output is plain Parquet with a text column. It is not GeoParquet, which stores WKB.

#### Coordinates

Coordinates are `x y [z [m]]`, as the source stores them. A position with M and no Z is `x y m`, and the letter `M` follows the type: `POINT M (1 2 9)`. In GeoJSON, GPX, KML and KMZ, x is the longitude and y the latitude. In a Shapefile, both are in the coordinate system of the file, and in a GeoPackage, in that of the table. They are read as 64-bit floats and written as the shortest decimal text that reads back to the same float. Digits beyond the precision of a float are not kept, and neither are trailing zeros.

#### Empty parts

A part without coordinates (a line, a ring, a polygon or a member of a collection) stays in its place as `EMPTY`: `MULTILINESTRING ((0 0, 1 1), EMPTY)`. An empty GPX `trkseg` is an example: it reads as `MULTILINESTRING ((2 1, 4 3), EMPTY)`. An empty part holds no value, so no note counts it. An empty point inside a MultiPoint of a GeoPackage is left out.

| Output | How an empty part is written |
|---|---|
| GeoJSON | As `[]`, as GDAL does. A strict GeoJSON reader may refuse a line or a ring written this way, because RFC 7946 asks for at least two positions |
| GPX | As a `trkseg` without points, as GDAL does |
| KML, KMZ | Left out, because a KML line needs two positions and a KML ring four. Only an empty outer ring with a filled hole is still written, so that the hole does not become the outline |

#### Coordinate system

The coordinate system travels as the `crs` field metadata of the `geometry` column and is never applied. It is `OGC:CRS84` for GeoJSON, GPX, KML and KMZ.

Arrow IPC and Parquet outputs keep this metadata. CSV, XLSX and the other tabular outputs have no field metadata, so the conversion report names the coordinate system in the `geodataReport` note.

### GeoJSON

A GeoJSON input is a FeatureCollection, a Feature or a bare geometry ([RFC 7946](https://www.rfc-editor.org/rfc/rfc7946.txt)). A fourth position element is read as M.

#### Properties as columns

The keys of `properties` become columns in the order in which they first appear. The values decide the type of a column:

- all booleans, all whole numbers or all numbers give a column of that type, and anything else gives text;
- a nested object or array becomes JSON text, and the numbers in it stay as the file writes them;
- a whole number beyond the signed 64-bit range stays exact as text;
- a column that also holds a number written with a decimal point or an exponent is text when a whole number in it is beyond 9,007,199,254,740,992, so that this whole number keeps its digits.

A whole number of any length therefore keeps its digits in a property, in an `id` and inside a nested object or array. A fraction, or a number with an exponent, in a property is read as a 64-bit float. One that is too large or too small for a float (`1e400`, `1e-400`) stays as text.

A `null` property is an empty cell. A property that is `null` in every feature is a text column of empty cells, except a property named `geometry`. That one is ignored when it is `null` in every feature, because the geometry column has its name.

#### Feature ids

The `id` of a feature becomes the `id` column. When any feature of the file has a property `id` that is not `null`, that property keeps the column `id` and the feature ids go into `feature_id`. A `_` is appended to that name while a property has it too.

The column of the feature ids has the field metadata `iqleb.geojson.feature_id` = `true`, and GeoJSON output finds the column by that mark. A text or number in it becomes the `id` of the feature, and an empty cell leaves `id` out. Every other column named `id`, such as an attribute of a Shapefile or a GeoPackage, stays in `properties`.

Parquet and Arrow IPC outputs keep the mark. GPX, KML, KMZ and the other tabular outputs write the column like any other.

#### The `crs` member

A `crs` member can stand on the file, a feature or a geometry, where PostGIS writes it. It is accepted only when it names a CRS84 URN: `urn:ogc:def:crs:OGC:1.3:CRS84` or `urn:ogc:def:crs:OGC::CRS84`. Any other value is refused, and the message names it. This includes `EPSG:4326`, because its axis order is ambiguous.

#### Damaged or invalid GeoJSON

| Input | Refusal |
|---|---|
| A damaged file: a flipped byte, a missing comma, colon or quote, a bad escape, a raw control character in a string, or a cut file | One sentence, `the JSON is damaged or not valid at line N, col N`, with the detail tag `json-damaged`. It never contains the wording of the parser |
| A key that occurs twice in one object, at any depth | The message names the key and the line and column where that object ends, as in [JSON input](json.md). Keeping one of the two values would lose the other |
| Valid JSON that is not GeoJSON, such as a missing `type` or a bad coordinate | A sentence of its own for each case, with the detail tag `json-refused` |

#### GeoJSON in a `.json` file

An uncompressed `.json` file is read as GeoJSON when the `"type"` of its top-level object is `FeatureCollection` or `Feature`. A `"type"` further down does not count. Any other `.json` file is read as [JSON](json.md).

The first 4 KiB are searched. When they reach a top-level `"features"` first, the rest of the file is searched too, because a program that sorts the names writes `"type"` after it.

GeoJSON in a `.json` file converts to Markdown and to the tabular outputs other than `.json`, and to nothing else. Name the file `.geojson` to convert it to `.json`, GPX, KML or KMZ.

#### Writing empty cells

GeoJSON output writes an empty cell as `null`, with one exception. In a column that some feature of a GeoJSON, GPX, KML or KMZ input lacks, every empty cell is left out, an explicit `null` too. Writing `null` in such a column would make features that share few properties grow with rows times columns: 10,000 features with one of 4,000 properties each (0.6 MB) would become 509 MB.

The reader marks these columns with the field metadata `iqleb.geojson.sparse` = `true`, which Parquet and Arrow IPC outputs keep. GPX, KML and KMZ outputs leave every empty cell out.

### GPX

Iqleb reads GPX 1.0 and 1.1. A file gives one table for each kind that it holds. Choose one with `--table`. The default is the first of `waypoints`, `routes`, `tracks` and `track_points` that has rows.

| Table | One row per | Geometry |
|---|---|---|
| `waypoints` | `wpt` | Point, Z from `ele` |
| `routes` | `rte` | LineString |
| `tracks` | `trk` | MultiLineString, one line per `trkseg` |
| `track_points` | `trkpt`, with `track` and `segment` (both from 0) | Point |

Without `--table`, the [`sheetChosen`](../../notes.md) note says how many other kinds were not converted and how to choose one or all. Waypoints, routes and tracks count as kinds. `tracks` and `track_points` hold the same points in two shapes and count as one, so a file that holds only tracks gives no such note.

#### GPX values as columns

These standard elements are columns, and those that no row uses are left out: `name`, `cmt`, `desc`, `src`, `link`, `link_text`, `sym`, `type`, `ele`, `time`, `magvar`, `geoidheight`, `fix`, `sat`, `hdop`, `vdop`, `pdop`, `ageofdgpsdata`, `dgpsid`, `speed`, `course` and `number`.

- `time` stays the text as written.
- Extension children, such as the heart rate from a watch, become text columns named by their local name.
- `lat` and `lon` must be inside WGS 84 degrees.
- Elevation goes into Z only when every vertex of the geometry has one. Otherwise it is dropped for that geometry and counted.

Spaces and empty elements follow these rules:

- Text is kept as written, with the spaces around it. This covers `name`, `cmt`, `desc`, `src`, `link_text`, `sym`, `type` and extension values. Such an element that is empty is an empty string, and a missing one is null.
- A blank extension element that has attributes gives no value.
- An empty or blank value never replaces another one of the same column.
- Spaces around numbers, times and links are formatting and are left out. An empty number, time or link is null.

#### GPX values without a place in the table

The `geodataDropped` note counts these values:

- On route points (`rtept`): a route is one row, so its points give only their position and elevation. Every other text on them, every link directly on them, and every further position in their extensions, such as the shaping points of Garmin files, is counted.
- On track points: a track is one row too. When `tracks` is written because no `--table` was given, the times, names, extension values and other values of its points beyond position and elevation are counted, and the note names `--table track_points`. Naming a table, or `all`, gives no such note, as for `sheetChosen`.
- On the file itself: `metadata`, the same elements directly under `gpx` as in GPX 1.0, and the `extensions` of the file are in no table. `bounds` and `time` are not counted, because most programs write them into every file, and neither is `creator`. With `--table all`, the note of each table counts the values of the file.
- The `extensions` of a track segment, which are in no table.

#### Writing GPX

| Row | GPX element |
|---|---|
| Point | A waypoint, or a track point when the table has `track` and `segment` |
| LineString | A route |
| MultiLineString | A track |
| Polygon, MultiPoint, MultiPolygon or collection | Refused; the message names the type |
| A row without a geometry | Dropped and counted |

Waypoints come first, then routes, then tracks, as the GPX schema asks. Rows of one kind keep their order.

For track points, a change of the `track` value starts a new `trk`, and a change of the `segment` value starts a new `trkseg`. GPX holds neither value, only the order. Reading gives back positions counted from 0: among all `trk` elements in the file, those of MultiLineString rows included, and among the `trkseg` elements of a track. A value other than that position is counted in the `geodataDropped` note. A number such as `1.0` counts as `1`.

`ele` is the height of the point. An `ele` column with another value goes into `extensions`.

#### Values that go into GPX extensions

A column with no GPX element goes into `extensions`. So does a value that its GPX element cannot hold, under its own column name. The elements hold these values:

| Element | Value |
|---|---|
| `ele`, `geoidheight`, `hdop`, `vdop`, `pdop`, `ageofdgpsdata` | A decimal number |
| `magvar` | A decimal number from 0 to less than 360 |
| `sat`, `number` | A whole number from 0 |
| `fix` | One of `none`, `2d`, `3d`, `dgps` and `pps` |
| `time` | A date and time such as `2026-10-03T10:00:00Z`; the zone is optional |
| `link` | A text that is not blank |

A number such as `1e-7` is written in full, as `0.0000001`.

Each column in `extensions` is an element in the namespace `https://github.com/Iqleb/Iqleb`, because the GPX 1.1 schema asks for a namespace there. The address is only a name, and nothing is fetched. GDAL and QGIS read such an element under the column name.

Some column names cannot be the name of an XML element. Such a name is changed, and the `geodataDropped` note counts the changed names:

- Each character outside the names of XML 1.0, fourth edition, becomes `_`. Later editions allow more characters, such as `ț`, but GDAL and QGIS refuse a whole file that has such an element.
- A name that starts with a digit gets a `_` in front.
- When the new name is taken, a number follows: `a b` beside `a_b` becomes `a_b_2`.

### KML and KMZ

A KML or KMZ file gives one table, `placemarks`, with these columns:

| Column | Source |
|---|---|
| `folder` | The names of the enclosing Document and Folder elements, joined by `/` |
| `name` | `name` |
| `description` | `description` as written, HTML included, in CDATA or not |
| `timestamp` | `TimeStamp/when` |
| `begin`, `end` | `TimeSpan` |
| One text column per name | `ExtendedData`, as `Data` or as `SimpleData` in `SchemaData` |

#### Text and spaces

- `name`, `description` and `ExtendedData` values are kept as written, with the spaces around them, as GDAL reads them.
- A name, description or value that holds elements, such as `<br/>` without CDATA, is the text between its tags exactly as the file writes it. The spaces around such a value are left out.
- A `name`, `description` or `ExtendedData` element that is empty is an empty string, and a missing one is null. An empty or blank value never replaces another one of the same column.
- Spaces around coordinates, times and folder names are left out, and an empty time is null.

#### KML geometries

Points, lines, linear rings, polygons with holes and `MultiGeometry` (a GeometryCollection) are read. So are the Google extensions `gx:Track` and `gx:MultiTrack`.

- The `when` times of a track are counted and dropped. An empty `gx:coord` is a moment without a position and is left out of the line. Its time and angles are counted with the others.
- Every ring of an `innerBoundaryIs` is a hole.
- A polygon has one outline, and a point, line or ring has one list of coordinates. Outer rings and `coordinates` elements after the first are therefore counted and dropped.
- `MultiGeometry` cannot say whether it was a Multi type or a collection, so KML and KMZ always read it as a GeometryCollection. A MultiPolygon written to KML reads back as a collection that holds its polygons.

#### KML content that is left out

These are counted and dropped, and nothing is fetched:

- styles, overlays, tours, regions and 3D models;
- network links, except the [links inside a KMZ](#network-links-inside-a-kmz);
- the `description` of a Document or Folder, which has no column;
- data values without a column: custom elements in `ExtendedData`, the `ExtendedData` of a track (heart rate and other arrays), folder or document, track angles, authors and links.

Settings for display only (`styleUrl`, `visibility`, `altitudeMode` and views) and the `id` of a placemark are left out without a note.

#### KMZ archives

KMZ is a ZIP and is read through the shared package limits. Iqleb reads the entry `doc.kml`, or else the first `.kml` entry, within the ceiling for expanded size.

KMZ output has one entry, `doc.kml`. GDAL does not open a KMZ with ZIP64 fields, so the output has none. A document of 4 GiB or more is therefore refused, and KML output holds it.

#### Network links inside a KMZ

A network link is followed when its `Link/href` (or else its `Url/href`) is a relative path to a `.kml` entry of the same archive, as GDAL writes for every layer. The document of that entry is read as if it stood in the place of the link. The name of the link itself is not added to `folder`.

The path is resolved from the folder of the entry that holds the link. It must then match an entry name exactly, and percent-escapes are not decoded.

Every other link is counted and dropped: a URL, an absolute path, a path with `?` or `#`, a path that climbs out of the archive, a missing entry or a nested KMZ. Nothing outside the archive is ever read.

Any other `.kml` entry that no followed link leads to is not read either. The `geodataDropped` note counts these files as unlinked KML files. A file that a dropped link names in another spelling (other case, percent-escapes, a backslash, a `?` or `#` part) is counted once, as the network link.

Pictures, nested KMZ files and the `__MACOSX/` copies in a ZIP made on macOS are left out without a note.

#### Writing KML

The first of the columns `timestamp` and `time` becomes `TimeStamp`. A row without such a time may have a `TimeSpan` from `begin` and `end`. These elements hold a year, a month, a date, or a date and time, such as `2026`, `2026-10`, `2026-10-03` and `2026-10-03T10:00:00Z`. Any other text, and an empty `folder`, goes into `ExtendedData` under its own column name.

### Between the formats

Geodata converts to GeoJSON, GPX, KML and KMZ, and to every tabular output. GeoJSON in a [`.json` file](#geojson-in-a-json-file) converts only to Markdown and to the tabular outputs other than `.json`.

Plain tables with a `geometry` column do not convert to GeoJSON, GPX, KML or KMZ. This includes the Parquet and Arrow IPC files that Iqleb writes from geodata, although they keep its field metadata. Convert the original geodata file instead.

GeoJSON, GPX, KML and KMZ outputs are refused unless the coordinate system of the geometry is WGS 84 longitude and latitude. The message names the one found.

| From | To | Mapping that crosses |
|---|---|---|
| KML `TimeStamp` | GPX `time` | The `timestamp` column becomes `time` when there is none and it holds a date and time |
| KML `description` | GPX `desc` | The `description` column becomes `desc` when there is none |
| GPX `desc`, `time` | KML `description`, `TimeStamp` | `desc` becomes `description`, and `time` becomes `TimeStamp` |
| GeoJSON `properties` | KML `ExtendedData` | One `Data` per column; `name` and `description` keep their elements |
| GeoJSON `id` | KML | An `ExtendedData` entry named `id`, or `feature_id` beside a property `id` |

GPX, KML and KMZ outputs write a carriage return as `&#13;`. They write a line feed or tab in a link or a KML property name as `&#10;` or `&#9;`. An XML reader changes the plain characters there.

#### What is counted as dropped

A target holds what it can and reports the rest in a `geodataDropped` note, which `--fail-on-loss` refuses. The note counts these losses on the way out:

- M values, for GeoJSON, GPX, KML and KMZ;
- characters that XML cannot hold;
- rows without a geometry, for GPX;
- GPX `track` and `segment` values other than their positions;
- column names that a GPX element cannot have.

It counts these losses on the way in:

| Input | Content that is counted |
|---|---|
| GeoJSON | Members with no column: on the `FeatureCollection` beside `features` (such as `title`), on a feature outside `properties`, and on a geometry beside its coordinates or members |
| GeoJSON, GPX, KML, KMZ, GeoPackage | Elevations of a geometry in which only some vertices have one |
| GeoJSON, Shapefile, GeoPackage | M values of a geometry in which only some vertices have one |
| GPX | Values on route points other than the elevation |
| GPX | Values of the file itself, such as its name |
| GPX | Values without a column, such as the media type of a link, an element that GPX does not define outside `extensions`, and an attribute inside `extensions`; the same on track points when `tracks` is written because no table was named |
| KML, KMZ | Styles, overlays, tours, regions, 3D models and [network links that are not followed](#network-links-inside-a-kmz) |
| KML, KMZ | Addresses, phone numbers and snippets |
| KML, KMZ | Descriptions of folders and documents |
| KML, KMZ | The `when` times of a track |
| KML, KMZ | Outer rings and coordinate lists after the first |
| KML, KMZ | Authors, links, track angles, and custom, track or folder data that no column holds |
| KMZ | KML files that no link leads to |
| GeoJSON, GPX, KML, KMZ | A further, different value for an attribute that a feature already has, such as a `properties.id` beside the `id` of the feature or a second GPX `link`. An empty further value in KML or GPX is not counted |

These GeoJSON members are not counted as a loss:

- The `name` of a `FeatureCollection`, where GDAL writes the layer name, is counted as ignored in the `geodataReport` note instead.
- A `bbox`, which the geometry already holds, and a checked `crs` are not counted.

## Shapefile bundles (.shp)

The input is the `.shp` file. Iqleb finds the rest of the bundle beside it: the same name with the extension in any case (`layer.shx`, `layer.SHX`, `layer.Shx`), in the same folder only, never elsewhere. Zipped bundles are not read.

| Sibling | Role | If missing |
|---|---|---|
| `.shx` | Index of record offsets and lengths | Refused, naming `<name>.shx` |
| `.dbf` | Attributes, read by the [dBase reader](dbf-fixed-width.md) | Refused, naming `<name>.dbf` |
| `.prj` | Coordinate system text | The coordinate system is `undefined` |
| `.cpg` | Code page of the attribute text | The language-driver byte of the `.dbf` decides |

Two files for one extension, such as `layer.shx` and `layer.SHX` on a file system that tells them apart, are refused with both names. In a folder that cannot be listed, only the lower-case and then the upper-case name are tried.

### Rows and attributes

There is one row per feature, in file order. The `geometry` column comes first, then the `.dbf` fields with the types that the dBase reader gives them. A `.dbf` field named `geometry` is refused by name.

A record that the `.dbf` flags as deleted is skipped together with its shape and counted by the note of the dBase reader.

The encoding of the attributes comes from the first of these that is present:

1. `--input-encoding`.
2. The `.cpg`: UTF-8, or a Windows or DOS code page by number or name, such as `1256`, `ANSI 1256` or `windows-1256`. ISO-8859-1 and Latin-1 read as Windows-1252. A `.cpg` value that Iqleb does not map is refused, and the message names it and the option.
3. The language-driver byte of the `.dbf`.

### Shapes

Point, MultiPoint, PolyLine and Polygon are read, with their Z and M variants. MultiPatch, and any other type code, is refused, and the message names it. Every record must have the type of the file or be null. A null shape leaves an empty `geometry` cell and is counted.

A PolyLine with one part is a `LINESTRING`, and one with several parts is a `MULTILINESTRING`.

In a Polygon, a clockwise ring is an outer ring and a counter-clockwise ring is a hole, as the format defines:

- A hole goes to the smallest outer ring that contains it, whatever the order of the rings, as GDAL does.
- One polygon is a `POLYGON`, and several are a `MULTIPOLYGON`.
- A counter-clockwise ring outside every outer ring stays a polygon of its own and is counted in the report.
- A record whose polygons lie over one another so often that sorting its rings needs more than 1,024 comparisons for each point is refused. The first 16 million comparisons do not count.

Rings and parts are never closed, re-wound, repaired or simplified.

### Z and M values

Z is read as an elevation. M is optional in the format and is read when present. An M below -10^38 is the "no data" value of the format and is left out.

Where the vertices of one geometry do not all carry an M (or Z) value, it is dropped from that geometry and counted in a `geodataDropped` note, which `--fail-on-loss` refuses. A coordinate that is not a finite number is refused, and the message names its record.

### Coordinate system of a Shapefile

The coordinate system is the `.prj` text as written, trimmed. It is carried as the `crs` metadata of `geometry` and never applied, matched or converted. A bundle without a `.prj` is `undefined`.

GeoJSON, GPX, KML and KMZ outputs accept the bundle only when the `.prj` is a WGS 84 geographic system: a root `GEOGCS` whose `DATUM` is WGS 84, such as `D_WGS_1984` or `WGS_1984`. A WGS 84 ellipsoid under another datum is not enough. Any other system is refused, and the message names it, `undefined` included.

### Shapefile checks and limits

- The `.shx` and the `.dbf` must hold the same number of records.
- The header length of the `.shp` is checked against the file size before any record is read.
- Every index entry is checked against the size of the `.shp`, and the length that a record declares against its index entry, before the content of that record is read.
- A `.shx` that does not match its `.shp` is refused as damaged.

Iqleb surveys the geometry once before the first batch, to count what the report states. A damaged record is therefore refused before any output is written.

| Limit | Value |
|---|---|
| One shape record | 256 MiB, and its expansion must fit the [memory share](parquet-arrow.md#conversion-memory) of the conversion |
| Vertices per file | 100,000,000 (a point counts as one) |
| Counts inside a record | Checked against the length of the record before any allocation |
| `.prj` | 64 KiB |
| `.cpg` | 256 bytes |

## GeoPackage (.gpkg)

A GeoPackage is an SQLite file. It is read through the [SQLite reader](sqlite.md), read-only, with the size, page and value limits of that reader. A file with no `gpkg_contents` table is refused, and the message names that table.

### Choosing a feature table

Each feature table that is listed in `gpkg_contents` and has a column in `gpkg_geometry_columns` is one table. `--list-tables` lists these tables and `--table` chooses one. The default is the first.

- A table listed as features whose geometry column is missing from `gpkg_geometry_columns` is not offered and is counted.
- A file with no feature table is refused, and the message names what it does hold, such as `1 raster tile tables`.
- The three lists that a GeoPackage is read from (`gpkg_contents`, `gpkg_geometry_columns` and `gpkg_spatial_ref_sys`) must be ordinary stored tables. A view or a virtual table under one of these names counts as missing.

### Columns

The `geometry` column comes first, whatever the source column is called. The other columns follow in table order, with the value rules of the SQLite reader. The primary key `fid` is an ordinary column. A `BOOLEAN` column reads as the number stored, 0 or 1. Another column named `geometry` is refused by name.

### Geometry blobs

A geometry blob is the GeoPackage binary header (`GP`, version 0, flags, SRS id and an optional envelope) and ISO or extended WKB, in either byte order. Point, LineString, Polygon, the Multi types and GeometryCollection are read, with Z and M.

- A null cell, or a blob flagged empty with no WKB, leaves an empty cell and is counted.
- A point whose x and y are both NaN is empty, whatever its Z or M is, and is written as `POINT EMPTY`.
- Except in such an empty point, an infinite value, or an x or y that is not a finite number, is refused, and the message names the row.
- A Z or M that is NaN is no value and is left out. A line, polygon or Multi geometry where only some positions have one loses the others too, which the `geodataDropped` note counts.
- Curves and surfaces (CircularString, CompoundCurve, CurvePolygon, MultiCurve, MultiSurface, PolyhedralSurface, TIN and the like) and ExtendedGeoPackageBinary are refused, and the message names the type and the row.

The envelope and the SRS id of the blob itself are not used. The SRS of `gpkg_geometry_columns` governs the column.

### Coordinate system of a GeoPackage

The coordinate system comes from `gpkg_spatial_ref_sys` and is carried, never applied:

| Source | Coordinate system |
|---|---|
| An entry with an authority | `AUTHORITY:code`, such as `EPSG:4326` |
| An entry whose authority is `NONE` | Its definition text |
| The SRS ids 0 and -1 | `undefined` |
| An SRS id that the table does not hold | Refused; the message names the id |

GeoJSON, GPX, KML and KMZ outputs accept `EPSG:4326`, because GeoPackage stores x as longitude and y as latitude. They also accept `OGC:CRS84` and a definition text that is a WGS 84 geographic system by the rule for a [`.prj`](#coordinate-system-of-a-shapefile). Any other system is refused, and the message names it.

### GeoPackage content that is left out

The conversion report counts the content that is ignored:

| Content | Note |
|---|---|
| R-tree indexes and extension tables | `geodataReport`, which is not a loss |
| Raster tile and gridded coverage tables, attribute tables and other content tables | `geodataDropped`, which `--fail-on-loss` refuses |
| Ordinary user tables that are absent from `gpkg_contents` | `geodataDropped` |

SQLite internal tables, `gpkg_` and `gpkgext_` tables, virtual tables and the storage tables of R-tree and full-text indexes do not count as unlisted user tables. Spatial queries, indexes and views are not read.

### GeoPackage limits

Iqleb surveys the geometry once before the first batch, to count what the report states. A damaged record is therefore refused before any output is written.

| Limit | Value |
|---|---|
| Blob size | The limit of the SQLite reader for one value; its expansion must fit the memory share of the conversion |
| Counts inside a blob | Checked against the length of the blob before any allocation |
| Geometry nesting (collections) | 16 levels |
| Rows in `gpkg_contents` and in `gpkg_geometry_columns` | 60,000 each; a file with more in one of them is refused, and the message names the table |
| Vertices per file | 100,000,000 |

The table and column names of the feature tables are charged to the memory budget of the conversion before they are held. A file that needs more is refused with `GeoPackage names` as the stage.

## Geodata refusals and limits

This section covers GeoJSON, GPX, KML and KMZ. Shapefile bundles and GeoPackage files have their refusals and limits in the sections above.

A refusal names the cause. These stop a file:

| Input | Cause |
|---|---|
| GeoJSON | The file declares a coordinate system other than CRS84 |
| GeoJSON | A position is not two to four finite numbers |
| GPX, KML, KMZ | The XML declaration names an encoding other than UTF-8, or the input is UTF-16 |
| GPX, KML, KMZ | A DOCTYPE declares entities or has an internal subset in brackets, or the file uses an entity other than the five predefined ones and numeric references. Nothing external is ever read |
| GPX, KML, KMZ | The root element is not `gpx` or `kml` |
| GPX | `lat` or `lon` is missing, is not a number, or is outside WGS 84 degrees |
| KML, KMZ | A coordinate tuple is not two or three numbers |
| KMZ | The file is not a ZIP, or has no `.kml` entry |
| KMZ | The network links form a cycle, nest past the limit, or link to an entry that is not a valid KML document |
| All four | An attribute is named `geometry`. A GeoJSON property of that name that is `null` in every feature is [ignored](#properties-as-columns) instead |

| Limit | Value |
|---|---|
| Document in memory | 32 times the file size must fit the memory share of the conversion |
| KMZ entries read | Together within the expansion ceiling of the shared package limits. An entry linked twice counts twice, each time by the larger of its compressed and expanded size. 32 times their total size must fit the memory share of the conversion |
| KMZ network links followed inside the archive | 8 levels |
| JSON nesting | 128 levels |
| XML element nesting | 128 levels, counted through the KMZ links that lead to an entry |
| Geometry nesting (collections) | 16 levels |
| Attributes per XML element | 256 |
| Attribute columns | 10,000 |
| One text value | 16 MiB |
| Vertices per file | 100,000,000 |
| GeoJSON features | 20,000,000 |

## Measured time and memory

These conversions ran on 2026-12-16 with the release CLI on 4 logical CPUs (Xeon 2.1 GHz, 16 GB) and the default memory budget. They were measured with `/usr/bin/time -v`.

### GeoJSON, GPX, KML and KMZ

The inputs are files made by `ogr2ogr` from one generated layer of points with a name, an elevation and a time. The KMZ is the KML file zipped as `doc.kml`, because the LIBKML driver of GDAL had not finished 500,000 features after 10 minutes.

| Input | Table | Output | Time | Peak memory |
|---|---|---|---|---|
| GeoJSON, 500,000 Point features, 86.6 MiB | | CSV, 31 MiB | 3.1 s | 1.13 GiB |
| GeoJSON | | Parquet, 4.1 MiB | 2.8 s | 1.13 GiB |
| GPX, one track of 500,000 points, 70.8 MiB | `tracks` (1 row) | CSV, 9.4 MiB | 1.8 s | 0.57 GiB |
| GPX | `tracks` | Parquet, 3.2 MiB | 2.0 s | 0.57 GiB |
| GPX | `track_points` | CSV, 36 MiB | 2.3 s | 0.71 GiB |
| GPX | `track_points` | Parquet, 5.1 MiB | 2.4 s | 0.72 GiB |
| KML, 300,000 Placemarks, 86.8 MiB | | CSV, 21 MiB | 2.8 s | 1.01 GiB |
| KML | | Parquet, 2.9 MiB | 2.6 s | 1.01 GiB |
| KMZ, 3.3 MiB holding that KML | | CSV, 21 MiB | 2.6 s | 1.01 GiB |
| KMZ | | Parquet, 2.9 MiB | 2.5 s | 1.01 GiB |

Every run stays inside the vertex limit and the memory share.

A KML file of 500,000 Placemarks (144.7 MiB) is refused before reading, as the limit for a document in memory says: 32 times its size (4632 MiB) is more than the memory share of that machine (3405 MiB). A KML export from GDAL of about 100 MiB or more therefore needs a larger budget.

### Shapefile and GeoPackage

The input is a large layer made by `ogr2ogr`: 1,500,000 nine-sided polygons with 15,000,000 vertices, and a whole-number, a text and a decimal attribute.

| Input | Output | Time | Peak memory |
|---|---|---|---|
| Shapefile (`.shp` 309 MiB, `.dbf` 163 MiB) | CSV, 368 MiB | 7.8 s | 24 MB |
| Shapefile | Parquet, 82 MiB | 5.8 s | 112 MB |
| GeoPackage (499 MiB) | CSV, 358 MiB | 9.2 s | 41 MB |
| GeoPackage | Parquet, 91 MiB | 7.5 s | 109 MB |

Both stay far inside the vertex limit (100,000,000) and the memory share.

## Tests and fixtures

### GeoJSON, GPX, KML and KMZ fixtures

The fixtures in `core/tests/fixtures/geodata/` are hand-written in the shape that each kind of producer emits:

- a GPS watch: Garmin `TrackPointExtension` heart rate and cadence, and two segments;
- a phone tracking app: a GPX 1.0 route, track and speed;
- Google Earth: nested folders, `ExtendedData`, `TimeStamp`, a style, a ground overlay and a network link;
- a GIS export: Arabic place names, a polygon and a feature without geometry.

The fixtures include no file saved by a real GPS watch, phone tracking app or Google Earth, and reading such files has not been exercised.

Files saved by GDAL 3.8.4 (`ogr2ogr`) are in [`core/tests/fixtures/geodata/ogr2ogr/`](../../../../core/tests/fixtures/geodata/ogr2ogr/README.md), with the commands that made them: a GeoJSON file, a KML file with `Schema` and `SchemaData`, a KMZ, and a GPX file with waypoints, a route, a two-segment track and a GDAL extension field. All have Arabic names. `core/tests/geodata/ogr2ogr_exports.rs` converts each to CSV and Parquet.

These properties of GDAL files show in the output:

- KML `SimpleData` stays text whatever type the `Schema` declares, and GDAL writes a boolean to KML as `1` or `0`.
- The LIBKML driver of GDAL writes every KMZ as a `doc.kml` that only links to `layers/<layer>.kml` in the same archive. The linked layer is read.
- The LIBKML driver gives every line and polygon vertex an altitude of 0, so those geometries read with a Z value.

A seeded byte-flip and truncation test, `core/tests/geodata/geojson_damage_wording.rs`, covers the wording of the refusal of a damaged GeoJSON file.

### Shapefile and GeoPackage fixtures

The tests build most bundles and databases byte by byte in `core/tests/geodata/`, in the shape in which QGIS, ArcGIS and OpenStreetMap exports write them: Windows-1256 Arabic attribute text with and without a `.cpg`, deleted records, holes, Z and M values, and a GeoPackage with extension tables, an R-tree and a raster tile table.

Files saved by GDAL 3.8.4 (`ogr2ogr`) are in [`core/tests/fixtures/geodata/gdal/`](../../../../core/tests/fixtures/geodata/gdal/README.md), with the commands that made them. They are fuzz seeds too. They hold points, lines, polygons with holes, Point Z, a Windows-1256 `.dbf` with and without its `.cpg`, and GeoPackages with R-tree indexes, `gpkg_ogr_contents`, the metadata extension tables and a raster tile table. `core/tests/geodata/gdal_exports.rs` converts each to CSV and GeoJSON.

- GDAL writes the language-driver byte `0x00` for a Windows-1256 table, so that bundle without its `.cpg` needs `--input-encoding windows-1256`.
- A null number, which GDAL writes as asterisks, reads as an empty cell.

Files saved by QGIS and ArcGIS and an OpenStreetMap extract have not been read. The Shapefile and GeoPackage routes stay Beta until they are.
