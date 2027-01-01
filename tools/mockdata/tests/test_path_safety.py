from __future__ import annotations

import json

import pytest

from mockdata import DatasetSpec, RunRequest, SequentialColumn
from mockdata.cli import main

UNSAFE = ("../escape", "..", ".", "a/b", "a\\b", "/abs", "C:x", "", "nul\0byte")


@pytest.mark.parametrize("name", UNSAFE)
def test_a_schema_name_that_is_not_one_path_component_is_refused(name):
    with pytest.raises(ValueError, match="schema name"):
        DatasetSpec(name=name, columns=(SequentialColumn("id"),))


@pytest.mark.parametrize("name", UNSAFE)
def test_a_profile_that_is_not_one_path_component_is_refused(name, tmp_path):
    with pytest.raises(ValueError, match="profile"):
        RunRequest(schemas=["events"], rows=1, formats=["csv"], profile=name, output_root=tmp_path)


@pytest.mark.parametrize("name", [value for value in UNSAFE if value])
def test_a_subdir_that_is_not_one_path_component_is_refused(name, tmp_path):
    with pytest.raises(ValueError, match="subdir"):
        RunRequest(schemas=["events"], rows=1, formats=["csv"], subdir=name, output_root=tmp_path)


def test_a_spec_file_cannot_write_outside_the_output_root(tmp_path):
    spec = tmp_path / "spec.json"
    spec.write_text(
        json.dumps({"name": "../../../stolen", "columns": [{"type": "sequential", "name": "id"}]}),
        encoding="utf-8",
    )
    out = tmp_path / "deep" / "out"
    with pytest.raises(SystemExit, match="schema name"):
        main(["generate", "--spec", str(spec), "--rows", "2", "--formats", "csv", "--out", str(out)])
    assert not list(tmp_path.rglob("stolen*"))
    assert not out.exists()


def test_profile_dir_cannot_climb_out_of_the_output_root(tmp_path):
    out = tmp_path / "deep" / "out"
    with pytest.raises(SystemExit, match="profile"):
        main(["generate", "--schema", "events", "--rows", "2", "--formats", "csv",
              "--profile-dir", "../../climbed", "--out", str(out)])
    assert not list(tmp_path.rglob("*.csv"))
