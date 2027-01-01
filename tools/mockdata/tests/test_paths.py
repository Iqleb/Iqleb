from __future__ import annotations

from pathlib import Path

from mockdata import human_size
from mockdata.paths import find_repo_root, repo_root


def test_human_size_scales_kb_mb_gb():
    assert human_size(512) == "0.5 KB"
    assert human_size(6618) == "6.5 KB"
    assert human_size(1024 * 1024) == "1.0 MB"
    assert human_size(2 * 1024**3) == "2.00 GB"


def test_find_repo_root_finds_the_clone_from_deep_inside_it():
    assert find_repo_root(Path(__file__)) == repo_root()


def test_find_repo_root_is_none_outside_any_repo():
    assert find_repo_root(Path(Path(__file__).anchor)) is None
