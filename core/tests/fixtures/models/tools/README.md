# Model exports from open tools

A 2-unit cube exported by three open 3D tools, and a
[bracket exported by OpenSCAD](#openscad), a free CAD program.
`core/tests/model_formats/tool_exports.rs` reads and converts the cube files.
The cube files were made on 2026-12-16 on Ubuntu 24.04 (noble, amd64) with the Ubuntu
packages below, installed with
`apt-get install -y --no-install-recommends blender meshlab prusa-slicer`.

| Tool | Package version |
| --- | --- |
| Blender | `blender` 4.0.2+dfsg-1ubuntu8 (Blender 4.0.2) |
| PrusaSlicer | `prusa-slicer` 2.7.2+dfsg-1build2 |
| MeshLab | `meshlab` 2020.09+dfsg1-2build2 (`meshlabserver`) |

These are tool exports of a modeled cube, not slicer, CAD or 3D-scanner
files from real work.

## Fixtures

| File | Made by | Content |
| --- | --- | --- |
| `blender-cube.obj`, `blender-cube.mtl` | Blender | 8 `v`, 6 `vn`, 14 `vt`, six quad faces with `v/vt/vn` corners, object `Cube`, `s 0`, materials `Red` and `Blue` in a separate `.mtl` |
| `blender-cube.ply` | Blender | `binary_little_endian` 1.0, 8 vertices with float normals and `uchar` RGBA colors, six quad faces (`list uchar uint`) |
| `blender-cube.stl` | Blender | ASCII STL, 12 facets, `solid Exported from Blender-4.0.2` |
| `prusaslicer-cube.stl` | PrusaSlicer | binary STL, 12 triangles, written from `blender-cube.stl` and placed on the bed (`z` from 0 to 2) |
| `prusaslicer-cube.obj` | PrusaSlicer | 8 `v` and 12 triangle `f` lines, no normals, written from `blender-cube.stl` |
| `meshlab-cube.ply` | MeshLab | `binary_little_endian` 1.0, 8 vertices with normals and colors, 12 triangle faces (`list uchar int`), written from `blender-cube.ply` |

## How they were made

Blender, with the script below saved as `blender_export.py`:

```sh
blender -b --factory-startup --python blender_export.py -- OUT
```

```python
import sys
import bpy

out = sys.argv[sys.argv.index("--") + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
cube = bpy.context.active_object
cube.name = "Cube"
red = bpy.data.materials.new("Red")
red.diffuse_color = (0.8, 0.1, 0.1, 1.0)
blue = bpy.data.materials.new("Blue")
blue.diffuse_color = (0.1, 0.2, 0.8, 1.0)
cube.data.materials.append(red)
cube.data.materials.append(blue)
for polygon in cube.data.polygons:
    polygon.material_index = polygon.index % 2
colors = cube.data.color_attributes.new("Col", "BYTE_COLOR", "POINT")
for index, item in enumerate(colors.data):
    item.color = ((index & 1) * 1.0, ((index >> 1) & 1) * 1.0, ((index >> 2) & 1) * 1.0, 1.0)
bpy.ops.wm.obj_export(filepath=out + "/blender-cube.obj", export_selected_objects=False, export_uv=True, export_normals=True, export_materials=True, export_triangulated_mesh=False, forward_axis="Y", up_axis="Z")
bpy.ops.wm.ply_export(filepath=out + "/blender-cube.ply", export_selected_objects=False, export_colors="SRGB", export_normals=True, export_uv=False, ascii_format=False, export_triangulated_mesh=False, forward_axis="Y", up_axis="Z")
bpy.ops.export_mesh.stl(filepath=out + "/blender-cube.stl", ascii=True, use_selection=False, axis_forward="Y", axis_up="Z")
```

PrusaSlicer and MeshLab, in `OUT`. `meshlabserver` needs an X display with
OpenGL; it ran on a virtual X display (`DISPLAY=:99`, Mesa software
rendering):

```sh
prusa-slicer --export-stl --output prusaslicer-cube.stl blender-cube.stl
prusa-slicer --export-obj --output prusaslicer-cube.obj blender-cube.stl
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 meshlabserver -i blender-cube.ply -o meshlab-cube.ply -m vc vn
```

## Loading Iqleb's outputs

Each fixture was converted to both other formats with
`iqleb convert FIXTURE -o OUTPUT --to FORMAT` (exit 0 for all twelve), and
every output was loaded headless. The results are in
[`docs/reference/formats/models.md`](../../../../../docs/reference/formats/models.md#fixtures-and-what-was-not-tested).

```sh
blender -b --factory-startup --python blender_load.py -- OUTPUT...
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 meshlabserver -i OUTPUT -o reloaded.ply
prusa-slicer --info OUTPUT
```

`blender_load.py` is not in the repository. It imports each file into an empty scene with
`bpy.ops.wm.obj_import`, `bpy.ops.wm.ply_import` or
`bpy.ops.import_mesh.stl` and prints the mesh objects, vertices, triangles
and bounding-box size. `meshlabserver` was run on the STL and PLY outputs and
`prusa-slicer --info` on the STL and OBJ outputs.

## OpenSCAD

`openscad-bracket-binary.stl` and `openscad-bracket-ascii.stl` are one part in
both STL encodings: an L-shaped bracket of 40 by 20 by 30 units with two
drilled holes, 124 facets, volume 6,125.
`core/tests/model_formats/cad_exports.rs` checks the bounds, the facet count and
the volume, and converts both files to OBJ and PLY.

Both files were made on 2026-12-24 on Ubuntu 24.04 (noble, amd64) with the
package `openscad` 2021.01-6build4, from this source saved as `bracket.scad`:

```openscad
$fn = 12;
difference() {
  union() {
    cube([40, 20, 5]);
    cube([5, 20, 30]);
  }
  translate([25, 10, -1]) cylinder(d = 8, h = 7);
  translate([-1, 10, 20]) rotate([0, 90, 0]) cylinder(d = 6, h = 7);
}
```

```sh
openscad --export-format binstl -o openscad-bracket-binary.stl bracket.scad
openscad --export-format asciistl -o openscad-bracket-ascii.stl bracket.scad
```

The facet order can differ between two runs of OpenSCAD; the set of facets does
not.

On 2026-12-24 both files were converted with `iqleb` to OBJ and PLY, and one OBJ
and one PLY back to STL. All six outputs were loaded by two programs that share
no code with Iqleb:

| Program | Result |
| --- | --- |
| trimesh 5.2.6 | 124 faces, 40 by 20 by 30, volume 6,125 to within 0.01, watertight after merging equal vertices |
| Assimp 5.3 (`assimp info` and `assimp export`, package `assimp-utils` 5.3.1+ds-2build1) | 124 faces and the same corners |
