import re
import subprocess
from pathlib import Path

import pytest

from corpus_digest import directory_digest
from mockdata.cli import main
from mockdata import corpus
from mockdata.corpus import FAMILIES, write_corpus

LINE = re.compile(r"^corpus (\w+) seed (-?\d+) count (\d+) digest ([0-9a-f]{64})$")


def test_every_corpus_module_registers_a_family():
    registered = {FAMILIES[name].__module__.rsplit(".", 1)[1] for name in FAMILIES}
    modules = {path.stem for path in Path(corpus.__file__).parent.glob("*.py") if path.stem != "__init__"}
    assert registered == modules


def test_the_command_prints_one_line_with_the_directory_digest(tmp_path, capsys):
    assert main(["corpus", "delimited", "--seed", "7", "--count", "20", "--out", str(tmp_path / "o")]) == 0
    match = LINE.match(capsys.readouterr().out.strip())
    assert match.group(1, 2, 3) == ("delimited", "7", "20")
    assert match.group(4) == directory_digest(tmp_path / "o")


def test_the_line_repeats_for_one_seed_and_changes_for_another(tmp_path, capsys):
    lines = []
    for name, seed in (("a", "1"), ("b", "1"), ("c", "2")):
        main(["corpus", "parquet", "--seed", seed, "--count", "10", "--out", str(tmp_path / name)])
        lines.append(capsys.readouterr().out.strip().rsplit(" ", 1)[1])
    assert lines[0] == lines[1] != lines[2]


def test_a_nonempty_output_directory_is_refused(tmp_path):
    (tmp_path / "stale.csv").write_text("x")
    with pytest.raises(SystemExit):
        main(["corpus", "delimited", "--seed", "1", "--count", "3", "--out", str(tmp_path)])
    assert [p.name for p in tmp_path.iterdir()] == ["stale.csv"]


def test_a_zero_count_is_refused(tmp_path):
    with pytest.raises(SystemExit):
        main(["corpus", "delimited", "--seed", "1", "--count", "0", "--out", str(tmp_path / "o")])
    assert not (tmp_path / "o").exists()


def test_an_output_inside_a_git_checkout_is_refused(tmp_path):
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True, stdin=subprocess.DEVNULL)
    inside = tmp_path / "nested" / "out"
    with pytest.raises(SystemExit):
        main(["corpus", "delimited", "--seed", "1", "--count", "3", "--out", str(inside)])
    assert not inside.exists()


def test_an_unknown_family_is_refused(tmp_path):
    with pytest.raises(SystemExit):
        main(["corpus", "nope", "--seed", "1", "--count", "3", "--out", str(tmp_path / "o")])


def test_the_default_output_root_is_never_used(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    with pytest.raises(SystemExit):
        main(["corpus", "delimited", "--seed", "1", "--count", "3"])


def test_writing_a_duplicate_name_is_refused(tmp_path):
    FAMILIES.add("dup", lambda seed, count: iter([("a.csv", b"1"), ("a.csv", b"2")]))
    try:
        with pytest.raises(ValueError):
            write_corpus("dup", 1, 2, tmp_path)
    finally:
        FAMILIES._entries.pop("dup")
