from __future__ import annotations

import json

import pytest

from mockdata.cli import main
from mockdata.manifest import INDEX_NAME, MARKDOWN_NAME


def test_list_reports_every_registry(capsys):
    assert main(["list"]) == 0
    out = capsys.readouterr().out
    for expected in ("Profiles", "Schemas", "Formats", "Column types:", "Distributions:"):
        assert expected in out


def test_list_json_is_machine_readable(capsys):
    assert main(["list", "--json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert "customers" in payload["schemas"]
    assert payload["formats"]["excel"]["max_rows"] == 1_048_575
    assert payload["profiles"]["sample"]["rows"] == 10


def test_generate_writes_files_and_a_manifest(tmp_path, capsys):
    code = main(
        ["generate", "--schema", "events", "--rows", "20", "--formats", "csv,parquet",
         "--out", str(tmp_path)]
    )
    assert code == 0
    assert (tmp_path / "custom" / "csv" / "events_custom.csv").exists()
    assert (tmp_path / "custom" / "parquet" / "events_custom.parquet").exists()
    assert (tmp_path / MARKDOWN_NAME).exists()
    assert "done: 2 files" in capsys.readouterr().out


def test_generate_by_profile_uses_the_profile_row_count(tmp_path):
    main(["generate", "--profile", "sample", "--formats", "csv", "--out", str(tmp_path)])
    payload = json.loads((tmp_path / INDEX_NAME).read_text(encoding="utf-8"))
    assert {entry["rows"] for entry in payload["entries"]} == {10}
    assert all(entry["path"].startswith("sample/") for entry in payload["entries"])


def test_dry_run_writes_nothing(tmp_path, capsys):
    assert main(["generate", "--profile", "small", "--out", str(tmp_path), "--dry-run"]) == 0
    assert list(tmp_path.iterdir()) == []
    assert "estimated total" in capsys.readouterr().out


def test_skip_existing_leaves_a_file_alone(tmp_path, capsys):
    args = ["generate", "--schema", "events", "--rows", "10", "--formats", "csv", "--out", str(tmp_path)]
    main(args)
    path = tmp_path / "custom" / "csv" / "events_custom.csv"
    stamp = path.stat().st_mtime_ns
    main([*args, "--skip-existing"])
    assert path.stat().st_mtime_ns == stamp
    assert "exists" in capsys.readouterr().out


def test_samples_writes_the_flat_committed_layout(tmp_path):
    assert main(["samples", "--out", str(tmp_path)]) == 0
    assert (tmp_path / "csv" / "customers_sample.csv").exists()
    payload = json.loads((tmp_path / INDEX_NAME).read_text(encoding="utf-8"))
    assert {entry["rows"] for entry in payload["entries"]} == {10}
    assert all(entry["checksum_sha256"] for entry in payload["entries"])


def test_manifest_command_re_renders(tmp_path):
    main(["generate", "--schema", "events", "--rows", "10", "--formats", "csv", "--out", str(tmp_path)])
    (tmp_path / MARKDOWN_NAME).unlink()
    assert main(["manifest", "--out", str(tmp_path)]) == 0
    assert (tmp_path / MARKDOWN_NAME).exists()


def test_a_spec_file_can_replace_a_built_in_schema(tmp_path):
    spec = {
        "name": "from_file",
        "description": "Loaded from JSON.",
        "columns": [
            {"type": "sequential", "name": "id", "start": 1},
            {"type": "categorical", "name": "kind", "categories": ["a", "b"], "weights": [3, 1]},
        ],
    }
    spec_path = tmp_path / "spec.json"
    spec_path.write_text(json.dumps(spec), encoding="utf-8")
    out = tmp_path / "out"
    assert main(["generate", "--spec", str(spec_path), "--rows", "15", "--formats", "csv",
                 "--out", str(out)]) == 0
    text = (out / "custom" / "csv" / "from_file_custom.csv").read_text(encoding="utf-8")
    assert text.splitlines()[0] == '"id","kind"'
    assert len(text.splitlines()) == 16


def test_generate_without_a_target_is_an_error():
    with pytest.raises(SystemExit):
        main(["generate"])


def test_rows_without_a_profile_is_an_error():
    with pytest.raises(SystemExit):
        main(["generate", "--schema", "events"])


def test_a_yaml_spec_file_loads(tmp_path):
    yaml = pytest.importorskip("yaml")
    spec = {
        "name": "yaml_schema",
        "description": "Loaded from YAML.",
        "columns": [
            {"type": "sequential", "name": "id", "start": 1},
            {"type": "string", "name": "label", "mode": "word"},
        ],
    }
    spec_path = tmp_path / "spec.yaml"
    spec_path.write_text(yaml.safe_dump(spec), encoding="utf-8")
    out = tmp_path / "out"
    assert main(["generate", "--spec", str(spec_path), "--rows", "12", "--formats", "csv",
                 "--out", str(out)]) == 0
    text = (out / "custom" / "csv" / "yaml_schema_custom.csv").read_text(encoding="utf-8")
    assert text.splitlines()[0] == '"id","label"'
    assert len(text.splitlines()) == 13


def test_manifest_prunes_an_entry_whose_file_is_gone(tmp_path, capsys):
    main(["generate", "--schema", "events", "--rows", "10", "--formats", "csv",
          "--out", str(tmp_path)])
    (tmp_path / "custom" / "csv" / "events_custom.csv").unlink()
    assert main(["manifest", "--out", str(tmp_path)]) == 0
    assert "pruned" in capsys.readouterr().out
