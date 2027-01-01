# 3D model family: contract, units, axes, materials and parsers

This record states how Iqleb models 3D files, which formats the Model family covers, and why every parser and writer is written in-house. What the built routes do in detail is described in [3D model formats](../../reference/formats/models.md).

- Status: Accepted
- Date: 2026-10-25, which is also the date of the evidence unless a line says otherwise

The family is approved as beta ([ruling 11](product-boundary-families-and-routes.md#route-rulings)) for conversion only: no mesh editing, repair, decimation or rescaling. The rule numbers in this record are those of [Choosing a dependency](../../engineering/dependency-policy.md#choosing-a-dependency).

This record is not legal advice. It adds no dependency.

## Decision

Every parser and writer is built in-house, in pure Rust, with no new crate.

- STL, OBJ and PLY are small, fixed, well-specified formats (rule 1). Their routes are built.
- glTF and GLB is a JSON document plus accessors over `serde` and `serde_json`, which the workspace already uses, so it adds no crate either. The glTF and GLB routes are not built; this record holds their design.
- Draco and meshopt compressed meshes are refused by name: no decoder passes rule 3.
- `gltf` 1.4.1 is the prepared fallback if the in-house glTF reader proves larger than estimated.

### Patent condition

The patent position of STL, OBJ and PLY has to be confirmed from the USPTO or Google Patents record. A format for which that is not possible stays unregistered. There is one exception, dated 2026-11-18: OBJ and PLY are registered at beta while that record is open for them. The project accepts that risk. [Verification](#verification) has the state for each format.

## Neutral model

The model holds indexed triangle meshes, one model per file:

- positions (`f32` triples, as stored; `f64` sources are narrowed only where the target is `f32`-only, and the report counts them);
- optional per-vertex normals, one texture-coordinate set, and `RGBA` vertex colors;
- named groups and objects as ranges of faces;
- one base-color material per group (factor and an optional texture reference);
- an optional declared unit and up axis, carried verbatim when present.

These are not in the model, so they are reported as dropped, with a count: animations, skins, morph targets, cameras, lights, extra UV sets, per-face attributes, vertex properties beyond color and normal, PBR beyond base color, and scene graphs.

The model has no scene graph, so a glTF node transform is applied to the positions. This is a representation adapter stated in the report, exactly what the file declares.

Scene graphs, materials and textures are partly kept. Of a scene graph, the node transforms stay in the positions and the mesh and node names are carried as groups; the graph itself is dropped. Materials are kept as base color plus a texture file reference. The design carries texture images as sibling files, never decoded, re-encoded or fetched. The built OBJ code references texture images by file name and does not copy them.

## Units and axes

Conversion never rescales or re-orients. The report states the convention assumed for the source and for the target. A declaration in the file is carried when the target has a slot for it; otherwise it is reported as dropped.

| Format | Unit | Up axis | Source of the statement |
|---|---|---|---|
| glTF, GLB | meters | +Y, right-handed, front faces +Z | [glTF 2.0 spec, "Coordinate System and Units"](https://github.com/KhronosGroup/glTF/blob/main/specification/2.0/Specification.adoc) (fetched 2026-10-25) |
| STL, OBJ, PLY | none stored | none stored | not verified from a primary source; treated as "unspecified" |

STL to glTF is therefore designed to write the numbers unchanged and report "source unit unspecified, target unit metres, no scaling applied". The same holds for the axes. Between STL, OBJ and PLY no convention differs, so those routes report nothing about units or axes.

## Fidelity table

This table is the contract of the whole family. The glTF/GLB column is not built. The [fidelity table of the built routes](../../reference/formats/models.md#fidelity-table) states what STL, OBJ and PLY do today.

A column states what its format keeps, as the source and as the target of a conversion. A feature survives only when both columns keep it. For example, PLY to OBJ keeps vertex normals, which both formats hold, and drops vertex colors, which OBJ does not hold.

K = kept exactly, E = converted exactly, D = dropped with a count, N = not
applicable.

| Feature | STL | OBJ | PLY | glTF/GLB |
|---|---|---|---|---|
| Triangles | K | K | K | K |
| Quads and polygons | N | E (triangulated, counted) | E (triangulated, counted) | N (strips and fans triangulated, counted) |
| Shared vertices | D (STL stores per-triangle vertices; stated) | K | K | K |
| Vertex normals | D (facet normals only) | K | K | K |
| Facet normals | K | D | D | D |
| Texture coordinates | D | K | D (also when a PLY file declares them as vertex properties) | K (set 0 only; others D) |
| Vertex colors | D | D | K | K (`COLOR_0`) |
| Groups and objects | D | K | D | D (mesh and node names carried as groups) |
| Materials | D | K by `.mtl` (base color, texture reference) | D | K base color only |
| Header text | K where the target has a slot | D | K as comment | D |
| Unit, axis declaration | N | N | N | K (fixed by spec) |
| Animation, skin, morph | N | N | N | D |

The report names every `D` row it hit, with the count.

## Multi-file formats

Siblings are found beside the input path only. A name with a directory separator, `..`, a drive prefix or a scheme is refused: the file it names is never opened. The built OBJ reader reports such a name as dropped, and the conversion goes on without the file. Siblings are read under the limits below and never fetched.

| Format | Rule |
|---|---|
| OBJ | The `.mtl` named by `mtllib` is read from beside the input and written beside the output. The design also copies the texture images named in it as sibling files; that is not built |
| glTF (not built) | External `.bin` and image files are read from beside the input; `data:` URIs are decoded under the size limits. A `.gltf` output writes a `.bin` beside it; GLB is single-file and is the default glTF output |

The output is the primary file plus its siblings in the output directory. A conversion never creates a folder or a bundle.

## Limits

Declared sizes are checked against the file size before any allocation. These are the starting values of the design, changed only on recorded evidence. The values in force for STL, OBJ and PLY, which also depend on the memory budget, are in [Limits and refusals](../../reference/formats/models.md#limits-and-refusals).

| Limit | Value |
|---|---|
| Vertices, faces | 20,000,000 each |
| Text line length (OBJ, ASCII PLY, `.mtl`) | 64 KiB |
| Binary STL triangle count | must equal `(file size - 84) / 50` |
| Binary PLY and GLB declared counts, chunk and buffer lengths | at most the remaining file size |
| Materials, textures, accessors | 4,096, 1,024 and 65,536 |
| JSON depth | `serde_json`'s 128 recursion limit |
| Sibling and decoded `data:` bytes | 256 MiB total |
| NaN and infinite coordinates | refused with the vertex index |

Cancellation is checked per 64Ki elements. The writers reserve from counted input size, never from a declared count.

## Scope

Every Model route is beta.

- The STL, OBJ and PLY routes graduate after the primary-source check of the format layouts and patents is recorded. That check is open, apart from the STL patents.
- The glTF and GLB routes graduate by the [beta checklist](../../reference/beta-routes.md#graduating-a-route-to-stable).
- The Model family is [last in priority](product-boundary-families-and-routes.md#decision), after the routes of the other families.

| Format | Read | Write | Tier |
|---|---|---|---|
| STL (binary, ASCII) | yes | yes | Beta |
| OBJ with `.mtl` | yes | yes | Beta |
| PLY (ASCII, both byte orders) | yes | yes | Beta |
| glTF 2.0 with siblings | designed, not built | designed, not built | Beta |
| GLB | designed, not built | designed, not built | Beta |
| glTF with Draco or meshopt | refused by name in the glTF design | no | not planned |
| STEP, IGES, other CAD kernels | no | no | not planned |
| 3MF, an open standard ([ISO/IEC 25422:2025](https://3mf.io/spec/), read 2026-12-22) | no | no | not planned |
| FBX, USD, Collada, `.blend` and other proprietary or scene formats | no | no | not planned |

## Options

Every option below was checked for the glTF, GLB, STL, OBJ and PLY routes. The crates were probed in a throwaway crate, with `default-features = false` where offered, on 2026-10-25. MSRV is the minimum supported Rust version. Ages count to that date.

| Option | License (SPDX; allowed by `deny.toml`) | Last release | MSRV 1.90.0 | Unsafe, native code | Dependencies added | Size |
|---|---|---|---|---|---|---|
| A. In-house, all formats (chosen) | repository license | n/a | n/a | none | none | about 1,700 lines (estimate): STL 200, OBJ and `.mtl` 450, PLY 450, glTF and GLB 600 |
| `stl_io` 0.11.0 | MIT; yes | 2026-03-15 | declares 1.85; probe passes | 0 `unsafe`, 911 lines | none | replaces 200 lines |
| `tobj` 4.0.5 | MIT; yes | 2026-08-02 | probe passes | 2 `unsafe`, 3,195 lines | none with defaults off | replaces 450 lines; OBJ only |
| `ply-rs-bw` 4.0.1 | MIT; yes | 2026-07-24 | declares 1.87; probe passes | 0 `unsafe`, 4,073 lines | `peg`, `indexmap`, `byteorder`, `hashbrown` | replaces 450 lines |
| `obj-rs` 0.7.4 | Apache-2.0 OR MIT; yes | 2024-09-28 | probe passes | 1 `unsafe` | `num-traits` | replaces 450 lines; 25 months since release |
| `gltf` 1.4.1 with `gltf-json` | MIT OR Apache-2.0; yes | 2024-05-10 | declares 1.61; probe passes | 0 `unsafe`, 13,199 lines | `gltf-derive` proc macro, `serde_json`, `byteorder`, `lazy_static`, and a second `syn` major | replaces 600 lines; 29 months since release |
| `mesh-loader` 0.1.13 | Apache-2.0; yes | 2024-10-15 | declares 1.60 | not audited | `roxmltree` | 0.1.x; format coverage not checked |
| `draco-rs` 0.1.3 | MIT (crate); yes | 2025-04-28 | not checked | binding to C++ Draco | native build | 4,742 downloads; Draco decode only |
| `meshopt` 0.7.0 | MIT OR Apache-2.0; yes | 2026-10-17 | declares 1.87 | C++ through `cc`, native | `cc` build, `bitflags` | meshopt codec only; C++ source |
| Unsupported | n/a | n/a | n/a | n/a | none | 0 lines; not chosen, because it delivers no model conversion |
| Helper process (Assimp, Blender) | not checked, so NOT free | not checked | n/a | native | helper binary | not chosen by rule 4: license unverified; also runtime weight |

Findings, each measured on 2026-10-25 unless cited:

- The probe graph of `gltf`, `stl_io`, `tobj`, `ply-rs-bw` and `obj-rs` (30 crates) passes `cargo +1.90.0 check`.
- `cargo deny check` against the repository `deny.toml` raised no advisory, ban or source finding against these crates. Its only errors were the probe crate's own missing license and the unmatched allowlist entries that a one-crate graph cannot match.
- No RustSec advisory exists for `gltf`, `gltf-json`, `stl_io`, `tobj`, `ply-rs`, `ply-rs-bw`, `obj-rs`, `mesh-loader`, `meshopt` or `draco-rs` in the advisory database commit of 2026-10-24.

These reasons speak against a library:

- No crate bounds hostile input for Iqleb. Each reads declared counts and sizes its own way, so the limits above need Iqleb's own code anyway. An in-house parser that checks counts first is the same size as a wrapper that bounds a library.
- All crates are parsers over trivial formats, not codecs. Rule 2 (hard or security-critical) does not apply to them; rule 1 does.

## Draco, meshopt and embedded images

These rules belong to the glTF design, which is not built. The design refuses meshes compressed with Draco or meshopt.

| Extension | Status | Finding |
|---|---|---|
| `KHR_draco_mesh_compression` | ratified | The extension's text grants a copyright license to the unmodified specification and "no licenses to any patent, trademark or other" right ([README](https://raw.githubusercontent.com/KhronosGroup/glTF/main/extensions/2.0/Khronos/KHR_draco_mesh_compression/README.md), fetched 2026-10-25). Draco itself is Apache-2.0 with a contributor patent grant ([LICENSE](https://raw.githubusercontent.com/google/draco/main/LICENSE), 2026-10-25), but it is C++ native code and the only Rust crate found, `draco-rs` 0.1.3, describes itself as bindings to the C++ library. A loader must fail when the extension is in `extensionsRequired` and it cannot decode: refuse by name. |
| `EXT_meshopt_compression` | ratified | The fetched extension text states no license or IP terms (2026-10-25). The `meshoptimizer` code is MIT ([LICENSE](https://raw.githubusercontent.com/zeux/meshoptimizer/master/LICENSE.md), 2026-10-25), but the `meshopt` crate compiles C++. No patent statement found: unverifiable means no. Refuse by name. |
| Embedded images (PNG, JPEG) | core spec | To be carried as bytes and written as sibling files; never decoded. No `image` dependency is needed. |
| `KHR_texture_basisu`, `EXT_texture_webp`, `EXT_texture_avif` | optional | Refused by name when required, dropped with a count otherwise. See [`image-codec-backends.md`](image-codec-backends.md) for the patent state of AVIF. |
| Other required extensions | | Refused by name. |

## Platforms, offline behavior and packaging

All parsers are pure Rust over bytes and `std::fs`, so they add no native library, helper, sidecar or installer content on Linux, macOS or Windows (CI status: [docs/ci.md](../../ci.md#current-actions-status)). They make no network call. In the glTF design, `data:` URIs are decoded locally and any other URI scheme is refused. No SBOM or notices entry changes under option A.

## Security surface

The parsers have no `unsafe` and no native code. Hostile input is the only exposure: declared counts, quadratic face fans in OBJ, NaN coordinates, truncated binary bodies, `..` in sibling names, `data:` bombs and deep JSON. Each has a limit above.

Each group of formats has a fuzz target in `core/fuzz`, because the parsers are pure functions over bytes. `model_decode` covers STL, OBJ and PLY. The glTF reader needs its own.

## Verification

| Claim | Status |
|---|---|
| glTF is meters, right-handed, +Y up | Verified, [glTF 2.0 spec](https://github.com/KhronosGroup/glTF/blob/main/specification/2.0/Specification.adoc), 2026-10-25 |
| GLB magic `0x46546C67`, JSON chunk `0x4E4F534A`, BIN chunk `0x004E4942` | Verified in the same spec, 2026-10-25 |
| glTF `uri` is a relative path without scheme or authority; absolute and `http://` URIs are optional extras | Verified in the same spec, 2026-10-25 |
| Crate licenses, release dates, declared MSRVs, dependency lists | Verified from the crates.io API, 2026-10-25 |
| `cargo +1.90.0 check`, `cargo deny`, `unsafe` counts, RustSec | Run locally, 2026-10-25 |
| STL, OBJ and PLY have no unit or axis; STL layout; PLY and OBJ layouts | Not verified from a primary source: `paulbourke.net` and the original 3D Systems and Wavefront documents did not answer, and no Stanford PLY document was consulted. The Library of Congress pages were read on 2026-11-01 (see [Patent record](../../reference/formats/models.md#patent-record)), but the layouts are not compared with a primary document. Counts as not free until the check is recorded |
| Patent status of STL (3D Systems, US 5,184,307, filed 1989) | Recorded 2026-11-01, see [Patent record](../../reference/formats/models.md#patent-record) |
| Patent status of OBJ and PLY | Open: no patent record was searched. The [patent record](../../reference/formats/models.md#patent-record) holds only Library of Congress statements. Counts as not free until the primary record is recorded; both formats are registered at beta under the [accepted risk](#patent-condition) |
| Draco and meshopt patent statements | Verified as absent or limited, per the table above |

## What would change this

- The patent record of a format cannot be confirmed: that format stays unregistered and the others proceed. OBJ and PLY are the [exception](#patent-condition).
- The in-house glTF reader exceeds about 1,000 lines in review: adopt `gltf` and `gltf-json` 1.4.1, and record the `cargo xtask deny` result in the pull request.
- A permissive, patent-clear, pure-Rust Draco or meshopt decoder with a recent release and no advisory appears: lift the refusal.
- Scene-graph output is wanted: it needs a new decision.

## Implementation

The readers, writers and limits of STL, OBJ and PLY are in `core/src/model/`. The family's matrix rows are in `core-formats/src/model.rs`.
