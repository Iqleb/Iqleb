# Geodata model decision: geometry as a tabular column

This record states how Iqleb models geodata files (GeoJSON, GPX, KML, KMZ, Shapefile and GeoPackage), why it parses them with its own code, and which evidence the decision rests on. The behavior in full detail is described in [Geodata](../../reference/formats/tabular/geodata.md).

- Status: Accepted
- Date: 2026-10-25, which is also the date of the evidence unless a line says otherwise

The decision applies the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency), whose rules are cited by number below, and the license list in [`deny.toml`](../../../deny.toml). It is consistent with [product boundaries: families and routes](product-boundary-families-and-routes.md), [media engine](media-engine.md), [image codec backends](image-codec-backends.md), [text layout and fonts](text-layout-shaping-font-policy.md) and [PDF page rendering](pdf-page-rendering.md).

This record is not legal advice. It adds no dependency.

## Decision

Option A, built in-house: geometry is a column of the Tabular family, and every parser and writer is code of this project over crates that were already in `Cargo.lock`. There is no Geo family, no new crate and no `Cargo.lock` change.

Every geodata route that exists is beta. No geodata code merges before the patent and license recheck [R1](#recheck-r1) is recorded for its format.

### Model

- A feature is a row.
- The geometry is a text column named `geometry`, first in the table. It holds OGC Simple Features WKT, such as `POINT Z (31.2 30.1 12)`.
- Attributes are ordinary columns in source order.
- The name `geometry` is part of the format mapping, a representation adapter, and not a rename by the user. A source attribute already called `geometry` is refused by name.

### No GeoParquet output

GeoParquet 2.0.0 stores WKB in a `BYTE_ARRAY` with the Parquet `GEOMETRY` or `GEOGRAPHY` logical type, and its `encoding` accepts only `"WKB"` (see the [evidence](#evidence-for-statements-about-the-formats)). A WKT text column is therefore a plain `Utf8` column, and Parquet output is plain Parquet, not GeoParquet. A GeoParquet writer is not built and needs its own decision.

### Product boundary

The decision stays inside the [product boundaries](../product-boundaries.md). Iqleb does no reprojection or other coordinate transformation, and no geometry repair, simplification, clipping, winding change, curve linearization or attribute edit. The decision adds no family and no cross-family route, so the boundaries need no change for it.

## Coordinate systems

### How the coordinate system is carried

The coordinate system (CRS) travels as the Arrow field metadata key `crs` on the `geometry` field, as the source declares it. It is never applied.

| Source | Value of `crs` |
|---|---|
| GeoJSON, GPX, KML, KMZ, which need no declaration by definition | `OGC:CRS84` |
| GeoPackage | An `AUTHORITY:code` string from `gpkg_spatial_ref_sys`, such as `EPSG:4326`, or the definition text when the authority is `NONE` |
| Shapefile with a `.prj` | The WKT text of the `.prj` |
| Shapefile without a `.prj`, GeoPackage SRS id 0 or -1 | `undefined` |

Tabular outputs that cannot hold field metadata, such as CSV and XLSX, get one line in the conversion report that names the CRS. This is explicit fidelity loss, which the product boundaries allow.

### Outputs that hold only WGS 84

GeoJSON, GPX, KML and KMZ outputs are refused unless the carried CRS is `OGC:CRS84` or a WGS 84 geographic CRS in longitude-latitude degrees.

- The refusal names the CRS as declared, such as `PROJCS["WGS_1984_UTM_Zone_37N"]`, `EPSG:3857` or `undefined`.
- A `.prj` with a root `GEOGCS` whose datum is WGS 84, such as `D_WGS_1984` or `WGS_1984`, counts as WGS 84. Matching a declared name is recognition, not transformation.
- `EPSG:4326` counts as WGS 84, because GeoPackage stores x as longitude and y as latitude, whatever axis order the CRS definition declares. A GeoPackage layer that carries it can be written to all four formats.
- An `undefined` CRS is refused, because writing it would assert WGS 84.

A parser option that declares the CRS of an input without one is not built. It would describe the input and so fit the product boundaries, but it is not part of this decision and needs its own proposal.

### The old GeoJSON `crs` member

RFC 7946 removed this member. An input that carries one is accepted only for the CRS84 URNs `urn:ogc:def:crs:OGC:1.3:CRS84` and `urn:ogc:def:crs:OGC::CRS84`. Anything else is refused and named. That includes `EPSG:4326`, whose declared axis order is ambiguous. The refusal applies to this member only, not to an `EPSG:4326` that a GeoPackage declares.

### Axis order

The geometry column is always (x, y[, z[, m]]): longitude or easting first, as the source stores it. The order is never swapped and never taken from the axis definition of the CRS. The GPX attributes `lat` and `lon` map to y and x. GeoParquet states the same rule for WKB.

## Geometry fidelity

### Types

The supported types are Point, LineString, Polygon, MultiPoint, MultiLineString, MultiPolygon and GeometryCollection (GeoJSON `GeometryCollection`, KML `MultiGeometry`).

- An empty geometry stays, as `POINT EMPTY`.
- A null geometry (GeoJSON `null`, a Shapefile null shape) is a NULL cell and is counted in the report.
- CircularString, CompoundCurve, CurvePolygon, MultiCurve, MultiSurface, Shapefile MultiPatch and any other type outside the list are refused by name. Linearizing a curve invents vertices, which is a transformation.

### Z and M

- Z is kept, as `Z` in WKT.
- M is kept where the source has it (Shapefile M and ZM, GeoPackage, WKT, and the fourth element of a GeoJSON position) and is written as `M` or `ZM` in WKT.
- GeoJSON, GPX and KML outputs do not hold M. Writing them drops M and counts the dropped values. RFC 7946 says positions SHOULD NOT exceed three elements.
- A Z or M that only some vertices of a geometry have is dropped from that geometry and counted.

### Rings

There is no closure repair and no winding change in either direction. In a Shapefile polygon:

- A clockwise ring of the part list starts a polygon.
- A counter-clockwise ring is a hole of the smallest polygon that contains it, wherever it stands in the list.
- A counter-clockwise ring that no polygon contains is a polygon of its own and is counted in the report.

### Precision

Coordinates are parsed as `f64` and written in the shortest decimal text that parses back to the same `f64`. Digits beyond `f64` precision are not preserved, and neither are trailing zeros as written.

## Multi-file inputs: the Shapefile set

The input is the `.shp` path that the user names. Siblings are looked up by the same stem in the same directory and never searched for elsewhere.

- `.shx` and `.dbf` are required. A missing one is refused with its expected name.
- `.prj` and `.cpg` are optional. A missing `.prj` gives `undefined`.
- Extensions match case-insensitively. Two candidates for one extension are refused.
- The memo sidecar of a dBase file has a rule of its own: lower case, then upper case, and the first that exists is used.
- A `.shx` or `.prj` is not an input format of its own. A `.dbf` given alone is read as a plain [dBase table](../../reference/formats/tabular/dbf-fixed-width.md), without geometry.
- A zipped bundle is not read, and reading one is not planned.

These checks run before any record is read:

- The length in the headers of the `.shp` and the `.shx` equals the size of the file.
- The length of the `.shx` is 100 + 8 x records.
- The record count of the `.dbf` equals the count of the `.shx`. The refusal gives both counts.

Every `.shx` entry must lie inside the `.shp`. Each entry is checked before its record is read, during a pass over the whole file that comes before any output is written.

## Attributes

### GeoJSON attributes

The keys of `properties` become columns in the order of first appearance, and their values decide the types. A nested object or array becomes JSON text, the flattening adapter that the product boundaries already allow.

The `id` of a feature becomes a column `id`, marked with the field metadata `iqleb.geojson.feature_id` = `true`. When any feature has a `properties.id` that is not null, that attribute keeps the column `id` and the feature ids go into `feature_id`.

GeoJSON output makes only the marked column the `id` of a feature. Every other `id` column stays in `properties`. Parquet and Arrow IPC keep the mark. GPX, KML, KMZ and the other tabular outputs write the column like any other.

These alternatives for the two kinds of id were not chosen:

- one column for both kinds, which loses one of them;
- always `properties`, which loses the feature ids;
- a choice by input format;
- writing both;
- moving only unique values.

### GPX attributes

Standard elements (`name`, `desc`, `cmt`, `src`, `link`, `sym`, `type`, `ele`, `time`, speed and the like) are columns. Extension children become text columns named by their local name. GPX time is never encoded as M.

`--table` chooses one of these tables:

| Table | Rows |
|---|---|
| `waypoints` | One Point row per waypoint |
| `routes` | One LineString row per route |
| `tracks` | One MultiLineString row per track, Z from `ele` |
| `track_points` | One row per point, with track and segment index and `time` |

### KML and KMZ attributes

There is one table, `placemarks`, with `name`, `description`, a `folder` path column, the time columns `timestamp`, `begin` and `end`, and the `ExtendedData` entries as text columns.

- Styles, overlays, tours and network links are counted and dropped. Nothing is fetched.
- A KMZ is a ZIP read through the shared package limits. Iqleb reads `doc.kml` or else the first `.kml`.
- A network link in a KMZ to a `.kml` entry of the same archive is read in place. No other link is followed.

### Shapefile attributes

Field types and values come from the dBase reader. The code page comes from `--input-encoding` when it is given, else from the `.cpg`, else from the language-driver byte. An unknown value is refused by name unless `--input-encoding` is given.

### GeoPackage attributes

Each feature table in `gpkg_contents` is one table through `--table`. Typed columns map through the value rules of the SQLite reader. The blob of the `gpkg_geometry_columns` column (GeoPackage header plus WKB) decodes to the `geometry` column. Raster tile, extension and R-tree tables are ignored with a count.

## Route table

| Format | Direction | Tier |
|---|---|---|
| GeoJSON (`.geojson`, `.json` by content) | Read and write. A `.json` input converts only to Markdown and to the tabular outputs other than `.json` | Beta |
| GPX | Read and write. Polygons, MultiPolygons, MultiPoints and collections are refused by name on write | Beta |
| KML | Read and write | Beta |
| KMZ | Read and write | Beta |
| Shapefile (`.shp` with siblings) | Read | Beta |
| Shapefile | Write | Not built and not planned: a multi-file output with a lossy DBF schema |
| GeoPackage | Read | Beta |
| GeoPackage | Write | Not built and not planned: an SQLite writer with the mandatory GeoPackage tables |
| Any geodata input to every Tabular output | Write | Beta, plain `Utf8` WKT; GeoParquet is not produced |
| Plain tabular input with a `geometry` column to GeoJSON, GPX, KML or KMZ | Write | Not built and not planned until users ask for it; the product boundaries would need no change |
| Zipped Shapefile bundle | Read | Not built and not planned |
| Reprojection of any kind | None | Out of scope (product boundaries) |

## Options

Sizes are estimates in lines, the unit that the other decision records use. "Buy" counts the crate sources including their inline tests. Crate versions of the tree are those of 2026-10-25.

| Option | License (allowed by `deny.toml`?) | Patents | Size (buy / build) | Security surface | Maintenance | MSRV 1.90.0, platforms, offline, packaging | Verdict |
|---|---|---|---|---|---|---|---|
| A. Geometry as a tabular column, built in-house | the project's own; reuses `serde_json` 1.0.154, `quick-xml` 0.42.0, `zip` 9.0.5, `rusqlite` 0.40.2 (all already allowed) | unverified for every format, see R1 | build about 3,400: WKT and model 500, GeoJSON 450, GPX 600, KML and KMZ 680, Shapefile 700, GeoPackage 500 | safe Rust, bounded readers, XML parsed by the audited `quick-xml` path, one fuzz target per parser | the project's own | no new crate; pure Rust on all three systems; no network; nothing to package | chosen |
| A'. Option A through crates | see crate table | as A | buy about 50,500 in eight crates, plus about 1,500 adapter lines | see crate table | see crate table | `Cargo.lock` grows | not chosen: fails rule 1 |
| B. A Geo family with native geometry types | as A | as A | build about 5,500: A plus a typed geometry model, one native writer per format and an explicit WKT bridge | as A, plus a second pipeline | the project's own | as A | not chosen: roughly 60 percent more code, a change to the product boundaries and a second route matrix, for no input or output that A lacks |
| U. Unsupported | n/a | n/a | 0 | none | n/a | none | not chosen: every component clears rule 3 in-house; it is the fallback if R1 contradicts a row |

### Crates evaluated (crates.io API, 2026-10-25)

| Crate | License | MSRV declared | Latest release | Finding |
|---|---|---|---|---|
| `geojson` 1.0.0 | `MIT/Apache-2.0` (legacy separator), allowed | none | 2026-03-16 | not chosen: `serde_json` already parses the format; adds `geo-types` and `tinyvec`; 6,979 lines, 2 `unsafe` tokens |
| `gpx` 0.10.0 | MIT, allowed | 1.67 | 2023-12-04 | not chosen: no release in 34 months; second XML parser `xml-rs` 0.8.29 (RUSTSEC-2022-0048 "unmaintained, may not be suited to untrusted data", withdrawn 2023-05-04); no input-limit option found (zero mentions of `limit` or `max_` in its source) |
| `kml` 0.15.0 | MIT OR Apache-2.0, allowed | none | 2026-10-21 | best buy candidate, not chosen: needs `quick-xml` 0.41.0 and `zip` 9.1.0 beside the tree's 0.42.0 and 9.0.5; its API was not audited for counts of dropped elements, and its source has 4 mentions of `limit` or `max_`; 5,146 lines |
| `shapefile` 0.9.0, `dbase` 0.8.0 | MIT, allowed | none (`dbase` edition 2024) | 2026-07-05 | not chosen: `dbase` duplicates the in-house DBF reader; 17 and 1 `unsafe` tokens; 8,517 and 7,081 lines |
| `wkt` 0.14.0, `wkb` 0.9.3 | MIT OR Apache-2.0, allowed | none | 2025-05-14, 2026-10-14 | not chosen: about 250 lines each in-house; 15 `unsafe` tokens each; `wkb` pulls `num_enum` |
| `geo-types` 0.7.20 | MIT OR Apache-2.0 | 1.75 | 2026-08-02 | not chosen: a geometry enum is about 100 lines |
| `geozero` 0.15.1 | MIT OR Apache-2.0 | 1.85 | 2025-12-11 | not chosen: multi-format hub; its graph was not probed, so it does not qualify (rule 4) |
| `geopackage` 0.13.0 | MIT OR Apache-2.0 | 1.95 | 2026-10-18 | not chosen: fails MSRV 1.90.0; 1,417 downloads |
| `gpkg` 0.1.0 | MIT OR Apache-2.0 | none | 2022-05-22 | not chosen: unmaintained, 3,018 downloads |
| `geoarrow-array`, `geoarrow-schema`, `geoparquet`, `geoarrow` 0.9.0 | MIT OR Apache-2.0 | 1.95 | 2026-09-11 | not chosen: fail MSRV; GeoParquet is not produced anyway |
| `flatgeobuf` 6.0.1 | BSD-2-Clause | 1.85 | 2025-12-28 | not needed: FlatGeobuf is out of scope |
| `proj` 0.31.0 | MIT OR Apache-2.0 | 1.85 | 2025-08-29 | not chosen: wraps native PROJ, and reprojection is out of scope |
| `geo` 0.33.1 | MIT OR Apache-2.0 | 1.88 | 2026-04-20 | not chosen: geometry algorithms (simplify, clip, repair) are out of scope |

### Dependency evidence

The crates were probed on Linux on 2026-10-25 in a scratch crate outside the tree, with `cargo-deny` 0.20.2, the advisory database head of 2026-10-24, `rust-version = 1.90.0` and a copy of `deny.toml`. Only Linux was exercised.

The probe held `geojson =1.0.0`, `gpx =0.10.0`, `kml =0.15.0`, `shapefile =0.9.0`, `wkt =0.14.0` and `wkb =0.9.3`, which gave 66 distinct crates.

- `cargo deny check licenses advisories bans sources` reports no license, advisory, ban or source failure from any third-party crate. The only errors are unused allowances, because the probe graph is smaller than that of Iqleb, and the missing license field of the probe crate itself.
- It warns about duplicates of `thiserror` (1 and 2) and `syn`.
- `cargo +1.90.0 check` passed.

The advisory database holds `quick-xml` RUSTSEC-2026-0194 and RUSTSEC-2026-0195 (denial of service, patched from 0.41.0) and three `zip` advisories patched from 9.0.0. The tree's versions of that date, 0.42.0 and 9.0.5, are past both. Each is a reason to keep XML and ZIP on the audited paths and add limits there, not to add a second parser.

## Evidence for statements about the formats

The sources were consulted on 2026-10-25; the last column says which were not read. "Excerpt" means that the primary page could not be reached (only crates.io and raw GitHub files could) and the statement came through search. An excerpt does not meet rule 4.

| Statement | Result | Source and status |
|---|---|---|
| GeoParquet describes geometry as WKT | false: WKB in a `BYTE_ARRAY` with the `GEOMETRY` or `GEOGRAPHY` logical type; `encoding` accepts only `"WKB"`; WKB axis order is always x, y; default CRS OGC:CRS84; `srid:0` means undefined | [GeoParquet specification, `geoparquet.md`](https://github.com/opengeospatial/geoparquet/blob/main/format-specs/geoparquet.md) 2.0.0, raw file read |
| GeoJSON holds only WGS 84, lon-lat | true; the `crs` member of the 2008 specification was removed; positions are longitude then latitude, altitude optional, a fourth element discouraged | RFC 7946 sections 3.1.1 and 4, from the RFC source in [`geojson/draft-geojson`](https://github.com/geojson/draft-geojson/blob/master/middle.mkd), raw file read; not the published RFC text |
| GPX holds only WGS 84 | true per the schema documentation: "all coordinates are relative to the WGS84 datum" | [topografix.com/gpx/1/1](https://topografix.com/gpx/1/1), excerpt |
| KML coordinates are WGS 84 lon-lat | not verified; the writers refuse a non-WGS 84 source regardless | OGC 12-007r2 not read; unverified |
| A Shapefile set is `.shp`, `.shx`, `.dbf`, `.prj`, `.cpg` | `.shp`, `.shx` and `.dbf` are in Esri's 1998 white paper; `.prj` and `.cpg` were not confirmed from a primary source; the decision treats only `.shx` and `.dbf` as required | [Esri Shapefile technical description, July 1998](https://www.esri.com/Library/Whitepapers/Pdfs/Shapefile.pdf), excerpt; `.prj` and `.cpg` unverified |
| Patents over GeoJSON | none known; IPR disclosures not read | [RFC 7946](https://datatracker.ietf.org/doc/rfc7946/) links the IETF IPR search; entries not read; unverified |
| Patents and license of GPX | none known; no license text found | topografix.com excerpts carry no license; Wikipedia-derived pages say "open format, no licence fees" (secondary); unverified |
| Patents and license of KML 2.3 and GeoPackage 1.4.0 | OGC documents "available on a royalty free, non-discriminatory basis" with a copyright notice and a license grant for use and copying | [OGC 12-007r2](https://portal.ogc.org/files/12-007r2) and [OGC 12-128r19](https://docs.ogc.org/is/12-128r19/12-128r19.html), excerpt; OGC legal page not read |
| Patents over Shapefile | none known; the Library of Congress entry says "See DBF" for licensing and patents and gives no terms | [LoC fdd000280](https://loc.gov/preservation/digital/formats/fdd/fdd000280.shtml), excerpt; Esri text not read; unverified |
| SQLite is public domain | the copyright page says the code is dedicated to the public domain; build scripts may carry other licenses | [sqlite.org/copyright.html](https://sqlite.org/copyright.html), excerpt; the repository bundles it already |
| WKT and WKB (OGC Simple Features) | no license or patent text read | OGC 06-103r4 not read; unverified |

## Recheck R1

R1 was due by 2026-11-15, and before any geodata code merged. It saves a snapshot of each primary page that the implementation relies on:

- the IETF IPR search for RFC 7946;
- the Topografix GPX terms;
- OGC 12-007r2 and 12-128r19 with the OGC legal page;
- the Esri Shapefile paper with any Esri licensing statement;
- OGC 06-103r4;
- the Esri and GDAL statements for `.prj` and `.cpg`.

A row whose source contradicts its statement, or that stays unreadable, makes that route unsupported, and the other rows stand. If rule 4 is read to cover formats and not only libraries, every geodata route is unsupported until R1 passes.

R1 was recorded on 2026-10-27 for GeoJSON, GPX, KML and KMZ, and on 2026-10-30 for Shapefile and GeoPackage. The evidence table above keeps the state of 2026-10-25, so its "unverified" entries stand.

## What would change this decision

- A patent or license statement, found by R1, that contradicts a row: that format becomes unsupported, and its prepared route stays recorded here.
- An in-house parser that passes its size limit, set as twice its estimate (Shapefile 1,400, KML 1,200 lines): adopt `shapefile` or `kml` for that format after its graph passes `cargo xtask deny` and the duplicate `quick-xml` and `zip` versions are resolved.
- A need for GeoParquet, or for typed geometry in Parquet or XLSX: a separate decision on the geometry logical type of the `parquet` crate, which was not checked here, or option B.
- A need for reprojection: a change to the product boundaries. `proj` wraps native code and fails the dependency policy as it stands.
- A repository MSRV of 1.95: `geopackage` and `geoarrow-*` are evaluated again.
- Users who ask to convert plain tabular files with a WKT column into GeoJSON, GPX or KML: a new proposal, with no change to the product boundaries.

## Consequences

- [`product-boundaries.md`](../product-boundaries.md) records that geodata joins Tabular. No family and no cross-family route is added.
- The implementation follows this record for the `geometry` column, the `crs` field metadata, the table names and the refusal wording.
- Shapefile and GeoPackage are read only.
- The [Geodata](../../reference/formats/tabular/geodata.md) page of the format reference describes the routes, limits and refusals.
