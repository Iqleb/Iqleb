from __future__ import annotations

from pathlib import Path

OUTPUT_SUBPATH = ("data", "test_datasets")
SAMPLE_SUBPATH = ("data", "test_datasets", "sample")


def find_repo_root(start: Path | None = None) -> Path | None:
    here = (start or Path.cwd()).resolve()
    for candidate in (here, *here.parents):
        if (candidate / ".git").exists():
            return candidate
    return None


def repo_root() -> Path:
    return find_repo_root() or find_repo_root(Path(__file__).parent) or Path.cwd()


def default_output_root() -> Path:
    return repo_root().joinpath(*OUTPUT_SUBPATH)


def sample_output_root() -> Path:
    return repo_root().joinpath(*SAMPLE_SUBPATH)


def require_component(kind: str, value: object) -> None:
    if (
        not isinstance(value, str)
        or value in ("", ".", "..")
        or any(mark in value for mark in "/\\:\0")
    ):
        raise ValueError(f"{kind} must be a single path component, got {value!r}")


def human_size(num_bytes: int) -> str:
    kb = num_bytes / 1024
    if kb < 1024:
        return f"{kb:.1f} KB"
    mb = kb / 1024
    if mb < 1024:
        return f"{mb:.1f} MB"
    return f"{mb / 1024:.2f} GB"
