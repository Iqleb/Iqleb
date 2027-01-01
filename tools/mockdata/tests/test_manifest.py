from __future__ import annotations

import json
import re

import pytest

from mockdata import ManifestIndex, RunRequest, generate, get_schema
from mockdata.manifest import INDEX_NAME, MARKDOWN_NAME

QUIET = lambda message: None  # noqa: E731 - a test-local null logger


@pytest.fixture
def generated(tmp_path):
    generate(
        RunRequest(
            schemas=["customers"],
            rows=50,
            formats=["csv", "parquet"],
            profile="small",
            output_root=tmp_path,
        ),
        log=QUIET,
    )
    return tmp_path


def test_every_required_field_appears_in_the_markdown(generated):
    text = (generated / MARKDOWN_NAME).read_text(encoding="utf-8")
    for required in (
        "customers_small.csv",
        "small/csv/customers_small.csv",
        "**Format**",
        "**Rows**",
        "**Columns**",
        "**Size**",
        "| Column | Type | Arrow type | Null % | Detail |",
        "### Schema `customers`",
        "One row per customer account",
    ):
        assert required in text, f"manifest is missing {required!r}"


def test_recorded_row_and_column_counts_match_the_data(generated):
    payload = json.loads((generated / INDEX_NAME).read_text(encoding="utf-8"))
    columns = len(get_schema("customers").columns)
    assert payload["entries"]
    for entry in payload["entries"]:
        assert entry["rows"] == 50
        assert entry["columns"] == columns
        assert entry["size_bytes"] == (generated / entry["path"]).stat().st_size
    assert len(payload["schemas"]) == 1
    assert len(payload["schemas"][0]["columns"]) == columns


def test_a_second_run_of_another_profile_keeps_the_first(generated):
    generate(
        RunRequest(
            schemas=["events"],
            rows=25,
            formats=["csv"],
            profile="large",
            output_root=generated,
        ),
        log=QUIET,
    )
    text = (generated / MARKDOWN_NAME).read_text(encoding="utf-8")
    assert "small/csv/customers_small.csv" in text
    assert "large/csv/events_large.csv" in text


def test_column_definitions_are_recorded_once_per_schema(generated):
    text = (generated / MARKDOWN_NAME).read_text(encoding="utf-8")
    assert text.count("| Column | Type | Arrow type | Null % | Detail |") == 1
    assert text.count("`customers_small.csv`") >= 1


def test_an_unreferenced_schema_is_pruned_with_its_last_file(generated):
    for path in (generated / "small").rglob("*.csv"):
        path.unlink()
    for path in (generated / "small").rglob("*.parquet"):
        path.unlink()
    ManifestIndex.load(generated).write_all()
    payload = json.loads((generated / INDEX_NAME).read_text(encoding="utf-8"))
    assert payload["schemas"] == []


def test_a_deleted_file_is_pruned_on_the_next_render(generated):
    (generated / "small" / "csv" / "customers_small.csv").unlink()
    index = ManifestIndex.load(generated)
    assert index.prune_missing() == ["small/csv/customers_small.csv"]
    index.write_all()
    text = (generated / MARKDOWN_NAME).read_text(encoding="utf-8")
    assert "customers_small.csv" not in text
    assert "customers_small.parquet" in text


def test_re_rendering_needs_no_regeneration(generated):
    before = (generated / "small" / "csv" / "customers_small.csv").stat().st_mtime_ns
    ManifestIndex.load(generated).write_all()
    after = (generated / "small" / "csv" / "customers_small.csv").stat().st_mtime_ns
    assert before == after


def test_an_empty_root_renders_a_manifest_that_says_so(tmp_path):
    ManifestIndex(tmp_path).write_all()
    assert "No datasets have been generated yet" in (tmp_path / MARKDOWN_NAME).read_text()


def test_a_corrupt_index_fails_loudly(tmp_path):
    (tmp_path / INDEX_NAME).write_text("{not json", encoding="utf-8")
    with pytest.raises(ValueError, match="not valid JSON"):
        ManifestIndex.load(tmp_path)


def _github_slug(heading: str) -> str:
    kept = re.sub(r"[^\w\- ]", "", heading.lower())
    return kept.replace(" ", "-")


def test_every_link_in_the_markdown_resolves_to_a_heading(tmp_path):
    generate(
        RunRequest(
            schemas=["customers", "text_edge"],
            rows=10,
            formats=["csv"],
            profile="small",
            output_root=tmp_path,
        ),
        log=QUIET,
    )
    markdown = (tmp_path / MARKDOWN_NAME).read_text(encoding="utf-8")
    slugs = [
        _github_slug(line.lstrip("#").strip())
        for line in markdown.splitlines()
        if re.match(r"#{1,6} ", line)
    ]
    anchors = set(re.findall(r"\]\(#([^)]+)\)", markdown))
    assert "schema-text_edge" in anchors
    assert anchors <= set(slugs)
