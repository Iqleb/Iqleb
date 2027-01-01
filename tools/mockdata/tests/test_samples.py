from __future__ import annotations

import json

import pyarrow.parquet as pq
import pytest

from mockdata import ManifestIndex, generate, sample_output_root, sample_request
from mockdata.manifest import INDEX_NAME, MARKDOWN_NAME

BYTE_COMPARED = {".csv", ".tsv", ".txt", ".json", ".jsonl"}
MANIFEST_FILES = {MARKDOWN_NAME, INDEX_NAME}

committed_corpus = pytest.mark.skipif(
    not (sample_output_root() / INDEX_NAME).exists(),
    reason="no committed sample corpus in this checkout — run `mockdata samples`",
)


@pytest.fixture(scope="module")
def regenerated(tmp_path_factory):
    root = tmp_path_factory.mktemp("sample")
    generate(sample_request(root=root), log=lambda message: None)
    return root


def relative_files(root):
    return {
        path.relative_to(root)
        for path in root.rglob("*")
        if path.is_file() and path.name not in MANIFEST_FILES
    }


@committed_corpus
def test_the_same_files_are_present(regenerated):
    assert relative_files(sample_output_root()) == relative_files(regenerated)


@committed_corpus
def test_every_committed_file_holds_ten_rows():
    payload = json.loads((sample_output_root() / INDEX_NAME).read_text(encoding="utf-8"))
    assert payload["entries"]
    assert {entry["rows"] for entry in payload["entries"]} == {10}


@committed_corpus
def test_text_formats_are_byte_identical(regenerated):
    root = sample_output_root()
    checked = 0
    for relative in sorted(relative_files(root)):
        if relative.suffix not in BYTE_COMPARED:
            continue
        checked += 1
        assert (root / relative).read_bytes() == (regenerated / relative).read_bytes(), (
            f"{relative} differs from what the generator now produces; "
            "re-run `mockdata samples` and commit the result"
        )
    assert checked > 0


@committed_corpus
def test_parquet_files_hold_identical_data(regenerated):
    root = sample_output_root()
    for relative in sorted(relative_files(root)):
        if relative.suffix != ".parquet":
            continue
        assert pq.read_table(str(root / relative)).equals(pq.read_table(str(regenerated / relative)))


@committed_corpus
def test_excel_files_hold_identical_cells(regenerated):
    openpyxl = pytest.importorskip("openpyxl")
    root = sample_output_root()
    for relative in sorted(relative_files(root)):
        if relative.suffix != ".xlsx":
            continue
        committed = openpyxl.load_workbook(str(root / relative), read_only=True)["data"]
        fresh = openpyxl.load_workbook(str(regenerated / relative), read_only=True)["data"]
        assert list(committed.values) == list(fresh.values)


@committed_corpus
def test_the_committed_manifest_describes_the_committed_files(regenerated):
    committed = json.loads((sample_output_root() / INDEX_NAME).read_text(encoding="utf-8"))
    fresh = json.loads((regenerated / INDEX_NAME).read_text(encoding="utf-8"))
    volatile = {"generated_at"}

    def strip(entry):
        entry = {k: v for k, v in entry.items() if k not in volatile}
        if entry.get("format") == "excel":
            for key in ("checksum_sha256", "size_bytes", "size_human"):
                entry.pop(key, None)
        return entry

    assert [strip(e) for e in committed["entries"]] == [strip(e) for e in fresh["entries"]]


@committed_corpus
def test_the_corpus_is_small_enough_to_belong_in_a_clone():
    total = sum(path.stat().st_size for path in sample_output_root().rglob("*") if path.is_file())
    assert total < 2 * 1024 * 1024, f"committed corpus grew to {total:,} bytes"


@committed_corpus
def test_the_committed_manifest_is_the_rendered_index():
    root = sample_output_root()
    index = ManifestIndex.load(root)
    from mockdata.manifest import render_markdown

    rendered = render_markdown(index.sorted_entries(), index.sorted_schemas()).splitlines()
    committed = (root / MARKDOWN_NAME).read_text(encoding="utf-8").splitlines()
    volatile = [i for i, line in enumerate(committed) if "rendered 20" in line]
    for index_of_line in volatile:
        rendered[index_of_line] = committed[index_of_line]
    assert rendered == committed


def test_text_edge_description_claims_only_a_subset_for_the_sample():
    from mockdata.schemas import get_schema

    description = get_schema("text_edge").description
    assert "Small profile only" not in description
    assert "holds only a subset" in description
