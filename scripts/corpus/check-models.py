import argparse
import datetime
import hashlib
import pathlib
import re
import subprocess
import sys
import tempfile

import numpy as np
import trimesh

SHARED_NOTE = "note: Converted: shared vertices written once per triangle ({count:,})."
NORMAL_NOTE = "note: Converted: facet normals computed from vertex winding ({count:,})."
BETA = "beta route: {source} to {target} runs normally but is still maturing; its limits are in docs/reference/beta-routes.md#{source}-to-{target}"
PLY_HEADER = """ply
format binary_little_endian 1.0
element vertex {vertices}
property float x
property float y
property float z
element face {faces}
property list uchar int vertex_indices
end_header
"""
COMMENT = b"https://github.com/mikedh/trimesh"
NUMBER = r"-?\d+(?:\.\d+)?(?:e-?\d+)?"
OBJ_VERTEX = re.compile(rf"v ({NUMBER}) ({NUMBER}) ({NUMBER})")
OBJ_FACE = re.compile(r"f ([1-9]\d*) ([1-9]\d*) ([1-9]\d*)")
STL_RECORD = [("normal", "<f4", 3), ("corners", "<f4", (3, 3)), ("attribute", "<u2")]
PLY_FACE = [("count", "u1"), ("indices", "<i4", 3)]
SOURCES = (
    ("binary.stl", {}),
    ("ascii.stl", {"file_type": "stl_ascii"}),
    ("binary.ply", {}),
    ("ascii.ply", {"encoding": "ascii"}),
    ("indexed.obj", {}),
)


def mesh(subdivisions):
    sphere = trimesh.creation.icosphere(subdivisions, 2.5)
    sphere.apply_scale([3.3, 1.0, 0.25])
    sphere.apply_translation([1000.5, -2.0, 0.001])
    return sphere


def load(path):
    loaded = trimesh.load(path, process=False, maintain_order=True, force="mesh")
    return np.asarray(loaded.vertices, dtype=np.float32), np.asarray(loaded.faces, dtype=np.int64)


def read_stl(data, header_text):
    faces = int.from_bytes(data[80:84], "little")
    if data[:80] != header_text.ljust(80, b"\0") or len(data) != 84 + 50 * faces:
        raise ValueError(f"STL header {data[:80]!r}, {faces} triangles in {len(data)} bytes")
    records = np.frombuffer(data, dtype=STL_RECORD, offset=84)
    corners = records["corners"]
    wide = corners.astype(np.float64)
    normals = np.cross(wide[:, 1] - wide[:, 0], wide[:, 2] - wide[:, 0])
    normals /= np.linalg.norm(normals, axis=1)[:, None]
    if not np.allclose(records["normal"], normals, rtol=0, atol=1e-5):
        raise ValueError("facet normals differ from the winding")
    if records["attribute"].any():
        raise ValueError("attribute bytes are not zero")
    return corners.reshape(-1, 3), np.arange(3 * faces).reshape(-1, 3)


def read_ply(data, vertices, faces):
    header = PLY_HEADER.format(vertices=vertices, faces=faces).encode()
    if not data.startswith(header) or len(data) != len(header) + 12 * vertices + 13 * faces:
        raise ValueError(f"PLY header or length: {data[:300]!r}, {len(data)} bytes")
    positions = np.frombuffer(data, dtype="<f4", count=3 * vertices, offset=len(header)).reshape(-1, 3)
    records = np.frombuffer(data, dtype=PLY_FACE, offset=len(header) + 12 * vertices)
    if (records["count"] != 3).any():
        raise ValueError("a PLY face is not a triangle")
    return positions, records["indices"].astype(np.int64)


def read_obj(data):
    positions, faces = [], []
    text = data.decode("ascii")
    if not text.endswith("\n"):
        raise ValueError("OBJ does not end with a newline")
    for line in text[:-1].split("\n"):
        if vertex := OBJ_VERTEX.fullmatch(line):
            if faces:
                raise ValueError("an OBJ vertex follows a face")
            positions.append(vertex.groups())
        elif face := OBJ_FACE.fullmatch(line):
            faces.append(face.groups())
        else:
            raise ValueError(f"unexpected OBJ line {line!r}")
    return np.array(positions, dtype=np.float32), np.array(faces, dtype=np.int64) - 1


def compare(out, source, source_vertices, source_faces):
    stl_source = source.suffix == ".stl"
    faces = len(source_faces)
    if out.suffix == ".stl":
        vertices, triangles = read_stl(out.read_bytes(), COMMENT if source.suffix == ".ply" else b"")
        want_vertices, want_faces = source_vertices[source_faces].reshape(-1, 3), np.arange(3 * faces).reshape(-1, 3)
    else:
        want_vertices = source_vertices[source_faces].reshape(-1, 3) if stl_source else source_vertices
        want_faces = np.arange(3 * faces).reshape(-1, 3) if stl_source else source_faces
        if out.suffix == ".ply":
            vertices, triangles = read_ply(out.read_bytes(), len(want_vertices), faces)
        else:
            vertices, triangles = read_obj(out.read_bytes())
    for name, got, want in (("vertices", vertices, want_vertices), ("faces", triangles, want_faces)):
        if got.shape != want.shape or not np.array_equal(got, want):
            raise ValueError(f"{name} differ from the source")
    seen_vertices, seen_faces = load(out)
    if not np.array_equal(seen_vertices[seen_faces], want_vertices[want_faces]):
        raise ValueError("trimesh reads other triangles")


def expected_stderr(source, out, vertices, faces):
    kind, target = source.suffix[1:], out.suffix[1:]
    lines = [BETA.format(source=kind, target=target)]
    if kind == "stl":
        lines.append(f"note: Left out facet normals ({faces:,}).")
    if kind == "ply" and target == "obj":
        lines.append("note: Left out header text lines (1).")
    if target == "stl" and kind != "stl":
        lines += [SHARED_NOTE.format(count=3 * faces - vertices), NORMAL_NOTE.format(count=faces)]
    return "".join(f"{line}\n" for line in lines)


def digests(folder):
    return {path.name: hashlib.sha256(path.read_bytes()).hexdigest() for path in folder.iterdir()}


def check(binary, folder, source, target):
    out = folder / f"{source.name}.out.{target}"
    out.unlink(missing_ok=True)
    before = digests(folder)
    run = subprocess.run([binary, "convert", str(source), "--to", target, "-o", str(out)], capture_output=True, text=True, encoding="utf-8", stdin=subprocess.DEVNULL, timeout=300)
    after = digests(folder)
    written = after.pop(out.name, None)
    if run.returncode != 0 or written is None:
        return [f"exit {run.returncode}: {run.stderr}"]
    problems = []
    if after != before:
        problems.append("another file appeared, vanished or changed")
    source_vertices, source_faces = load(source)
    if run.stdout != f"{source} → {out}\n":
        problems.append(f"stdout {run.stdout!r}")
    if run.stderr != expected_stderr(source, out, len(source_vertices), len(source_faces)):
        problems.append(f"stderr {run.stderr!r}")
    try:
        compare(out, source, source_vertices, source_faces)
    except Exception as error:
        problems.append(f"{type(error).__name__}: {error}")
    return problems


def main():
    parser = argparse.ArgumentParser(description="Check 3D model conversions against trimesh.")
    parser.add_argument("binary")
    args = parser.parse_args()
    binary = str(pathlib.Path(args.binary).resolve())
    checks = 0
    problems = []
    print(f"{datetime.date.today()} trimesh {trimesh.__version__}, numpy {np.__version__}")
    with tempfile.TemporaryDirectory() as temporary:
        for subdivisions in (1, 7):
            folder = pathlib.Path(temporary).resolve() / str(subdivisions)
            folder.mkdir()
            made = mesh(subdivisions)
            for name, options in SOURCES:
                made.export(folder / name, **options)
                source = folder / name
                vertices, faces = load(source)
                if len(faces) != len(made.faces) or not np.allclose(vertices[faces], made.vertices[made.faces], rtol=0, atol=1e-4):
                    raise SystemExit(f"trimesh did not write the mesh to {name}")
                for target in ("stl", "ply", "obj"):
                    if source.suffix == f".{target}":
                        continue
                    found = check(binary, folder, source, target)
                    checks += 1
                    label = f"{name} ({len(made.faces)} triangles) to {target}"
                    print(f"{'DIFF' if found else 'PASS':5} {label}")
                    problems += [f"{label}: {problem}" for problem in found]
    print(f"{checks} checks, {len(problems)} problems")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
