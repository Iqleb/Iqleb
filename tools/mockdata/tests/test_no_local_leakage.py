from __future__ import annotations

import gzip
import io
import socket
import zipfile
from pathlib import Path

import pyarrow.parquet as pq
import pytest

from mockdata.cli import main

SENTINEL = "zz-private-sentinel"


def payloads(path: Path):
    data = path.read_bytes()
    yield data
    if path.suffix == ".gz":
        yield gzip.decompress(data)
    elif path.suffix == ".xlsx":
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for name in archive.namelist():
                yield archive.read(name)
    elif path.suffix == ".parquet":
        metadata = pq.read_metadata(path)
        yield str(metadata).encode()
        yield str(metadata.metadata).encode()


@pytest.fixture
def private_environment(tmp_path, monkeypatch):
    home = tmp_path / SENTINEL
    home.mkdir()
    for variable in ("HOME", "USERPROFILE"):
        monkeypatch.setenv(variable, str(home))
    for variable in ("USER", "LOGNAME", "USERNAME", "HOSTNAME"):
        monkeypatch.setenv(variable, SENTINEL)
    monkeypatch.setattr(socket, "gethostname", lambda: SENTINEL)
    monkeypatch.chdir(home)
    return home


@pytest.mark.parametrize("compress", [[], ["--compress", "gzip"]])
def test_no_output_file_carries_a_local_path_or_identity(private_environment, tmp_path, compress):
    forbidden = [SENTINEL, str(tmp_path), str(Path(__file__).resolve().parents[1])]
    out = private_environment / "out"
    assert main(["generate", "--profile", "sample", "--checksums", "--out", str(out), *compress]) == 0
    files = [path for path in out.rglob("*") if path.is_file()]
    assert files
    leaks = [
        (path.name, needle)
        for path in files
        for payload in payloads(path)
        for needle in forbidden
        if needle.encode() in payload
    ]
    assert leaks == []
