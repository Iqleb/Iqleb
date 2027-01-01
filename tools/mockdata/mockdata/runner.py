from __future__ import annotations

import time
from dataclasses import dataclass, replace
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Callable, Iterable, Sequence

from .generator import DEFAULT_SEED, DataGenerator
from .manifest import ColumnInfo, ManifestEntry, ManifestIndex, SchemaInfo, now_stamp, sha256_of
from .paths import human_size, require_component, sample_output_root
from .profiles import get_profile
from .schemas import DatasetSpec, get_schema
from .writers import WriterOptions, get_writer, resolve_formats

Logger = Callable[[str], None]

SAMPLE_ROWS = 2_000


@dataclass(frozen=True)
class RunRequest:
    schemas: Sequence[str]
    rows: int
    formats: Sequence[str]
    output_root: Path
    profile: str = "custom"
    seed: int = DEFAULT_SEED
    options: WriterOptions = WriterOptions()
    checksums: bool = False
    skip_existing: bool = False
    subdir: str | None = None

    def __post_init__(self) -> None:
        require_component("profile", self.profile)
        if self.subdir:
            require_component("subdir", self.subdir)
        if self.rows < 0:
            raise ValueError(f"rows must not be negative, got {self.rows}")
        object.__setattr__(self, "output_root", Path(self.output_root))
        object.__setattr__(self, "formats", tuple(resolve_formats(self.formats)))
        object.__setattr__(self, "schemas", tuple(self.schemas))

    @property
    def layout(self) -> str:
        return self.profile if self.subdir is None else self.subdir


def sample_request(
    root: Path | None = None, seed: int = DEFAULT_SEED, checksums: bool = True
) -> RunRequest:
    profile = get_profile("sample")
    return RunRequest(
        schemas=profile.schemas,
        rows=profile.rows,
        formats=("all",),
        profile=profile.name,
        subdir="",
        output_root=root or sample_output_root(),
        seed=seed,
        options=WriterOptions(),
        checksums=checksums,
    )


@dataclass(frozen=True)
class PlannedFile:
    schema: str
    format: str
    path: Path
    rows: int
    skipped_reason: str = ""


def target_dir(root: Path, layout: str, format_name: str) -> Path:
    return root / layout / format_name if layout else root / format_name


def _stem(request: "RunRequest", format_name: str, schema: str) -> Path:
    directory = target_dir(request.output_root, request.layout, format_name)
    return directory / f"{schema}_{request.profile}"


def plan(request: RunRequest) -> list[PlannedFile]:
    planned: list[PlannedFile] = []
    for schema_name in request.schemas:
        spec = get_schema(schema_name)
        for format_name in request.formats:
            writer = get_writer(format_name)
            path = writer.target(_stem(request, format_name, schema_name), request.options)
            reason = _skip_reason(spec, format_name, request)
            planned.append(
                PlannedFile(schema_name, format_name, path, request.rows, reason)
            )
    return planned


def _skip_reason(spec: DatasetSpec, format_name: str, request: RunRequest) -> str:
    writer = get_writer(format_name)
    if not spec.supports(format_name):
        supported = ", ".join(sorted(spec.formats or ()))
        return f"schema {spec.name!r} declares formats {{{supported}}}"
    if spec.has_nested and not writer.supports_nested:
        return f"{format_name} cannot represent nested columns"
    if (
        writer.max_rows is not None
        and request.rows > writer.max_rows
        and request.options.excel_overflow == "skip"
    ):
        return f"{request.rows:,} rows exceeds the {format_name} limit of {writer.max_rows:,}"
    return ""


def generate(request: RunRequest, log: Logger = print) -> list[ManifestEntry]:
    index = ManifestIndex.load(request.output_root)
    produced: list[ManifestEntry] = []

    for item in plan(request):
        if item.skipped_reason:
            log(f"  skip  {item.format:<8} {item.schema:<10} — {item.skipped_reason}")
            continue
        if request.skip_existing and item.path.exists():
            log(f"  keep  {item.format:<8} {item.schema:<10} — {item.path.name} exists")
            continue
        produced.extend(_generate_one(request, item.schema, item.format, index, log))

    index.write_all()
    return produced


def _generate_one(
    request: RunRequest,
    schema_name: str,
    format_name: str,
    index: ManifestIndex,
    log: Logger,
) -> list[ManifestEntry]:
    spec = get_schema(schema_name)
    writer = get_writer(format_name)
    stem = _stem(request, format_name, schema_name)
    stem.parent.mkdir(parents=True, exist_ok=True)

    generator = DataGenerator(
        spec=spec, rows=request.rows, seed=request.seed
    )
    started = time.perf_counter()
    written = writer.write(stem, generator.schema, generator.batches(), request.options)
    elapsed = time.perf_counter() - started

    entries: list[ManifestEntry] = []
    for output in written:
        size = output.path.stat().st_size
        entry = ManifestEntry(
            file_name=output.path.name,
            path=output.path.relative_to(request.output_root).as_posix(),
            format=format_name,
            rows=output.rows,
            columns=len(spec.columns),
            size_bytes=size,
            description=_describe(spec, writer, output.rows, request),
            schema_name=schema_name,
            profile=request.profile,
            seed=request.seed,
            generated_at=now_stamp(),
            note=output.note,
            checksum_sha256=sha256_of(output.path) if request.checksums else None,
        )
        index.record(entry, schema_info(spec))
        entries.append(entry)
        note = f" ({output.note})" if output.note else ""
        log(
            f"  write {format_name:<8} {schema_name:<10} {output.rows:>12,} rows  "
            f"{human_size(size):>10}  {elapsed:6.1f}s  {entry.path}{note}"
        )
    return entries


def schema_info(spec: DatasetSpec) -> SchemaInfo:
    return SchemaInfo(
        name=spec.name,
        description=spec.description,
        columns=[
            ColumnInfo(
                name=column.name,
                logical_type=column.kind,
                arrow_type=str(column.arrow_type()),
                null_pct=column.null_pct,
                detail=column.summary(),
            )
            for column in spec.columns
        ],
    )


def _describe(spec: DatasetSpec, writer, rows: int, request: RunRequest) -> str:
    parts = [spec.description.strip()]
    parts.append(f"{rows:,} rows written as {writer.name}: {writer.description.strip()}")
    if writer.name == "parquet":
        parts.append(f"Row groups of {request.options.row_group_size:,} rows.")
    if request.options.compress and writer.supports_compression:
        parts.append(f"Stream-compressed with {request.options.compress}.")
    return " ".join(p for p in parts if p)


def estimate(request: RunRequest) -> list[tuple[PlannedFile, int]]:
    results: list[tuple[PlannedFile, int]] = []
    sample_rows = min(SAMPLE_ROWS, request.rows) or 1
    with TemporaryDirectory(prefix="mockdata-estimate-") as tmp:
        sample_request = replace(request, rows=sample_rows, output_root=Path(tmp))
        for item in plan(request):
            if item.skipped_reason:
                results.append((item, 0))
                continue
            spec = get_schema(item.schema)
            writer = get_writer(item.format)
            stem = _stem(sample_request, item.format, item.schema)
            stem.parent.mkdir(parents=True, exist_ok=True)
            generator = DataGenerator(spec=spec, rows=sample_rows, seed=request.seed)
            written = writer.write(stem, generator.schema, generator.batches(), request.options)
            sampled = sum(f.path.stat().st_size for f in written)
            capped_rows = min(request.rows, writer.max_rows or request.rows)
            if request.options.excel_overflow == "shard":
                capped_rows = request.rows
            results.append((item, int(sampled * capped_rows / sample_rows)))
    return results


def summarise(entries: Iterable[ManifestEntry]) -> str:
    entries = list(entries)
    if not entries:
        return "no files written"
    total = sum(e.size_bytes for e in entries)
    rows = sum(e.rows for e in entries)
    return f"{len(entries)} files · {rows:,} rows · {human_size(total)}"
