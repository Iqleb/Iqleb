from __future__ import annotations

import hashlib
import json
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable

from .paths import human_size

INDEX_NAME = "manifest.json"
MARKDOWN_NAME = "MANIFEST.md"
INDEX_VERSION = 1


@dataclass
class ColumnInfo:
    name: str
    logical_type: str
    arrow_type: str
    null_pct: float
    detail: str


@dataclass
class SchemaInfo:
    name: str
    description: str
    columns: list[ColumnInfo] = field(default_factory=list)

    @classmethod
    def from_dict(cls, payload: dict[str, Any]) -> "SchemaInfo":
        data = dict(payload)
        data["columns"] = [ColumnInfo(**c) for c in data.get("columns", [])]
        return cls(**data)


@dataclass
class ManifestEntry:
    file_name: str
    path: str
    format: str
    rows: int
    columns: int
    size_bytes: int
    description: str
    schema_name: str
    profile: str
    seed: int
    generated_at: str
    note: str = ""
    checksum_sha256: str | None = None

    @property
    def size_human(self) -> str:
        return human_size(self.size_bytes)

    def to_dict(self) -> dict[str, Any]:
        payload = asdict(self)
        payload["size_human"] = self.size_human
        return payload

    @classmethod
    def from_dict(cls, payload: dict[str, Any]) -> "ManifestEntry":
        data = dict(payload)
        data.pop("size_human", None)
        return cls(**data)


def now_stamp() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


class ManifestIndex:
    def __init__(self, root: Path) -> None:
        self.root = Path(root)
        self.entries: dict[str, ManifestEntry] = {}
        self.schemas: dict[str, SchemaInfo] = {}

    @classmethod
    def load(cls, root: Path) -> "ManifestIndex":
        index = cls(root)
        path = Path(root) / INDEX_NAME
        if not path.exists():
            return index
        try:
            payload = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            raise ValueError(f"{path} is not valid JSON ({exc}); delete it to start fresh") from None
        for entry in payload.get("entries", []):
            record = ManifestEntry.from_dict(entry)
            index.entries[record.path] = record
        for schema in payload.get("schemas", []):
            info = SchemaInfo.from_dict(schema)
            index.schemas[info.name] = info
        return index

    def record(self, entry: ManifestEntry, schema: SchemaInfo) -> None:
        self.entries[entry.path] = entry
        self.schemas[schema.name] = schema

    def prune_missing(self) -> list[str]:
        dropped = [key for key in self.entries if not (self.root / key).exists()]
        for key in dropped:
            del self.entries[key]
        referenced = {entry.schema_name for entry in self.entries.values()}
        for name in [n for n in self.schemas if n not in referenced]:
            del self.schemas[name]
        return dropped

    def sorted_entries(self) -> list[ManifestEntry]:
        return sorted(self.entries.values(), key=lambda e: (e.profile, e.schema_name, e.format))

    def sorted_schemas(self) -> list[SchemaInfo]:
        return [self.schemas[name] for name in sorted(self.schemas)]

    def save(self) -> None:
        self.root.mkdir(parents=True, exist_ok=True)
        payload = {
            "version": INDEX_VERSION,
            "updated_at": now_stamp(),
            "schemas": [asdict(schema) for schema in self.sorted_schemas()],
            "entries": [entry.to_dict() for entry in self.sorted_entries()],
        }
        (self.root / INDEX_NAME).write_text(
            json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )

    def write_all(self) -> tuple[Path, Path]:
        self.prune_missing()
        self.save()
        markdown_path = self.root / MARKDOWN_NAME
        markdown_path.write_text(
            render_markdown(self.sorted_entries(), self.sorted_schemas()), encoding="utf-8"
        )
        return markdown_path, self.root / INDEX_NAME


def _anchor(schema_name: str) -> str:
    return f"#schema-{schema_name.lower()}"


def render_markdown(
    entries: Iterable[ManifestEntry], schemas: Iterable[SchemaInfo] = ()
) -> str:
    entries = list(entries)
    schemas = list(schemas)
    lines: list[str] = []
    add = lines.append

    add("# Test dataset manifest")
    add("")
    add(
        "Generated mock data for exercising Iqleb's readers and writers. This file "
        "is written by `tools/mockdata` after every run — do not edit it by hand; "
        "run `mockdata manifest` to re-render it from `manifest.json`."
    )
    add("")
    add(
        "**Read this instead of opening the files.** Every row count, column type "
        "and null rate below is recorded at generation time, so the shape of a "
        "multi-gigabyte file can be established without reading a byte of it. "
        "Column definitions live once per schema under [Schemas](#schemas); each "
        "file names the schema it was generated from."
    )
    add("")

    if not entries:
        add("_No datasets have been generated yet. Run `mockdata generate --profile small`._")
        add("")
        return "\n".join(lines)

    total_bytes = sum(e.size_bytes for e in entries)
    total_rows = sum(e.rows for e in entries)
    add(
        f"{len(entries)} files · {total_rows:,} rows · {human_size(total_bytes)} on disk · "
        f"rendered {now_stamp()}"
    )
    add("")

    add("## Files")
    add("")
    add("| File | Path | Format | Schema | Rows | Columns | Size |")
    add("|---|---|---|---|---|---|---|")
    for entry in entries:
        add(
            f"| `{entry.file_name}` | `{entry.path}` | {entry.format} | "
            f"[`{entry.schema_name}`]({_anchor(entry.schema_name)}) | "
            f"{entry.rows:,} | {entry.columns} | {entry.size_human} |"
        )
    add("")

    add("## File details")
    add("")
    for entry in entries:
        add(f"### `{entry.path}`")
        add("")
        add(entry.description)
        add("")
        facts = [
            f"- **Format**: {entry.format}",
            f"- **Rows**: {entry.rows:,}",
            f"- **Columns**: {entry.columns}",
            f"- **Size**: {entry.size_human} ({entry.size_bytes:,} bytes)",
            f"- **Schema**: [`{entry.schema_name}`]({_anchor(entry.schema_name)})"
            f" · **Profile**: `{entry.profile}`",
            f"- **Seed**: `{entry.seed}` · **Generated**: {entry.generated_at}",
        ]
        if entry.note:
            facts.append(f"- **Note**: {entry.note}")
        if entry.checksum_sha256:
            facts.append(f"- **SHA-256**: `{entry.checksum_sha256}`")
        lines.extend(facts)
        add("")

    add("## Schemas")
    add("")
    add("Column definitions for every schema referenced above.")
    add("")
    for schema in schemas:
        add(f"### Schema `{schema.name}`")
        add("")
        if schema.description:
            add(schema.description)
            add("")
        add(f"{len(schema.columns)} columns.")
        add("")
        add("| Column | Type | Arrow type | Null % | Detail |")
        add("|---|---|---|---|---|")
        for column in schema.columns:
            detail = column.detail.replace("|", "\\|").replace("\n", " ")
            add(
                f"| `{column.name}` | {column.logical_type} | `{column.arrow_type}` | "
                f"{column.null_pct * 100:g}% | {detail} |"
            )
        add("")

    return "\n".join(lines)
