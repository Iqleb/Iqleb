from __future__ import annotations

import json

import pytest

from mockdata import RunRequest, generate
from mockdata.manifest import INDEX_NAME

QUIET = lambda message: None


def run(root, seed, **overrides):
    request = RunRequest(
        schemas=["customers", "nested", "text_edge"],
        rows=64,
        formats=["all"],
        output_root=root,
        seed=seed,
        checksums=True,
        **overrides,
    )
    return generate(request, log=QUIET)


def snapshot(root, entries):
    return {entry.path: (root / entry.path).read_bytes() for entry in entries}


def stable_manifest(root):
    payload = json.loads((root / INDEX_NAME).read_text(encoding="utf-8"))
    payload.pop("updated_at")
    for entry in payload["entries"]:
        entry.pop("generated_at")
    return payload


@pytest.fixture(scope="module")
def runs(tmp_path_factory):
    roots = [tmp_path_factory.mktemp(name) for name in ("first", "again", "other")]
    return [(root, run(root, seed)) for root, seed in zip(roots, (7, 7, 8))]


def test_one_seed_gives_byte_identical_files_in_every_format(runs):
    first, again, _ = (snapshot(root, entries) for root, entries in runs)
    assert first
    assert first == again


def test_another_seed_changes_every_file(runs):
    first, _, other = (snapshot(root, entries) for root, entries in runs)
    assert first.keys() == other.keys()
    assert [path for path in first if first[path] == other[path]] == []


def test_the_manifest_reproduces_apart_from_timestamps(runs):
    (first, _), (again, _), _ = runs
    assert stable_manifest(first) == stable_manifest(again)


@pytest.mark.parametrize("compress", ["gzip", "zstd"])
def test_compressed_output_reproduces(tmp_path, compress):
    from mockdata import WriterOptions

    options = WriterOptions(compress=compress)
    first, again = (tmp_path / "a", tmp_path / "b")
    assert snapshot(first, run(first, 7, options=options)) == snapshot(again, run(again, 7, options=options))
