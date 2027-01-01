from __future__ import annotations

import pytest

from mockdata.cli import main


def generate_args(tmp_path, *extra):
    return ["generate", "--rows", "2", "--out", str(tmp_path / "out"), *extra]


@pytest.mark.parametrize(
    ("extra", "message"),
    [
        (["--schema", "nope"], "unknown schema"),
        (["--schema", "events", "--formats", "nope"], "unknown format"),
    ],
)
def test_an_unknown_name_exits_with_the_known_set(tmp_path, extra, message):
    with pytest.raises(SystemExit, match=message):
        main(generate_args(tmp_path, *extra))
    assert not (tmp_path / "out").exists()


def test_a_negative_row_count_exits_cleanly(tmp_path):
    with pytest.raises(SystemExit, match="rows must not be negative"):
        main(["generate", "--schema", "events", "--rows", "-1", "--formats", "csv",
              "--out", str(tmp_path)])


@pytest.mark.parametrize("text", [None, "{not json", '{"columns": []}', "[]"])
def test_an_unusable_spec_file_exits_cleanly(tmp_path, text):
    spec = tmp_path / "spec.json"
    if text is not None:
        spec.write_text(text, encoding="utf-8")
    with pytest.raises(SystemExit, match="cannot load spec"):
        main(generate_args(tmp_path, "--spec", str(spec)))
    assert not (tmp_path / "out").exists()


@pytest.mark.parametrize("argv", [[], ["generate", "--profile", "nope"], ["corpus", "delimited"]])
def test_an_unparseable_command_line_exits_with_usage(argv, capsys):
    with pytest.raises(SystemExit) as stopped:
        main(argv)
    assert stopped.value.code == 2
    assert "usage:" in capsys.readouterr().err
