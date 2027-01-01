from __future__ import annotations

import argparse
import json
from pathlib import Path

from .columns import COLUMNS
from .corpus import FAMILIES, SCALED, SCALES, write_corpus
from .distributions import DISTRIBUTIONS
from .generator import DEFAULT_SEED
from .manifest import MARKDOWN_NAME, ManifestIndex
from .paths import default_output_root, find_repo_root, human_size, sample_output_root
from .profiles import PROFILES, get_profile
from .runner import RunRequest, estimate, generate, sample_request, summarise
from .schemas import SCHEMAS, DatasetSpec, get_schema
from .writers import WRITERS, WriterOptions, all_writer_names, get_writer


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="mockdata",
        description="Generate dynamic mock datasets for Iqleb's format tests.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    gen = sub.add_parser("generate", help="generate datasets")
    scale = gen.add_argument_group("scale")
    scale.add_argument(
        "--profile",
        choices=sorted(PROFILES),
        help="named scenario: sets rows and the schema set (see `mockdata list`)",
    )
    scale.add_argument("--rows", type=int, help="row count, overriding the profile's")
    scale.add_argument(
        "--schema",
        action="append",
        default=None,
        help="schema name; repeatable, or comma-separated. Overrides the profile's set.",
    )
    scale.add_argument(
        "--spec",
        type=Path,
        action="append",
        default=None,
        help="load a schema from a .json/.yaml file instead of the built-ins; repeatable",
    )

    out = gen.add_argument_group("output")
    out.add_argument(
        "--formats",
        default="all",
        help=f"comma-separated: {', '.join(all_writer_names())}, or all (default: all)",
    )
    out.add_argument(
        "--out",
        type=Path,
        default=None,
        help=f"output root (default: {default_output_root()})",
    )
    out.add_argument(
        "--profile-dir",
        default=None,
        help="subdirectory name for this run (default: the profile name, or 'custom')",
    )
    out.add_argument("--skip-existing", action="store_true", help="leave files that already exist")
    out.add_argument("--checksums", action="store_true", help="record SHA-256 per file (re-reads each file)")
    out.add_argument("--dry-run", action="store_true", help="measure a sample and print estimated sizes")

    shape = gen.add_argument_group("generation")
    shape.add_argument("--seed", type=int, default=DEFAULT_SEED, help=f"default: {DEFAULT_SEED}")
    shape.add_argument(
        "--codec",
        default="snappy",
        choices=["snappy", "zstd", "gzip", "lz4", "brotli", "none"],
        help="parquet compression (default: snappy)",
    )
    shape.add_argument("--row-group-size", type=int, default=128 * 1024)
    shape.add_argument(
        "--compress",
        choices=["gzip", "zstd"],
        default=None,
        help="also stream-compress the text formats (.csv.gz, .jsonl.zst, …)",
    )
    shape.add_argument(
        "--excel-overflow",
        choices=["cap", "shard", "skip"],
        default="cap",
        help=(
            "what to do past Excel's 1,048,575-row data limit: cap the file and "
            "note it in the manifest (default), shard into .partNN.xlsx files, or "
            "skip Excel entirely"
        ),
    )

    samples = sub.add_parser(
        "samples",
        help="regenerate the committed 10-row corpus (the only output that is checked in)",
    )
    samples.add_argument(
        "--out",
        type=Path,
        default=None,
        help=f"sample root (default: {sample_output_root()})",
    )
    samples.add_argument("--seed", type=int, default=DEFAULT_SEED)
    samples.add_argument(
        "--no-checksums",
        dest="checksums",
        action="store_false",
        help="omit the per-file SHA-256 that otherwise pins the committed corpus",
    )

    man = sub.add_parser("manifest", help=f"re-render {MARKDOWN_NAME} from the recorded index")
    man.add_argument("--out", type=Path, default=None, help="output root")

    corpus = sub.add_parser(
        "corpus",
        help="write a seeded corpus of structured variants of one defect class outside the repository",
    )
    corpus.add_argument("family", choices=FAMILIES.names())
    corpus.add_argument("--seed", type=int, required=True)
    corpus.add_argument("--count", type=int, required=True, help="number of files to write")
    corpus.add_argument("--out", type=Path, required=True, help="empty or missing directory outside any git checkout")
    corpus.add_argument("--scale", choices=SCALES, default=None, help="size tier of a scaled family (default ci)")

    listing = sub.add_parser("list", help="list schemas, formats, profiles and column types")
    listing.add_argument("--json", action="store_true", help="machine-readable output")

    return parser


def _split(values: list[str] | None) -> list[str]:
    out: list[str] = []
    for value in values or []:
        out.extend(part.strip() for part in value.split(",") if part.strip())
    return out


def _load_spec_file(path: Path) -> DatasetSpec:
    text = path.read_text(encoding="utf-8")
    if path.suffix in (".yaml", ".yml"):
        try:
            import yaml
        except ModuleNotFoundError:
            raise SystemExit(
                f"{path} is YAML but PyYAML isn't installed; "
                "install the 'yaml' extra or use a .json spec"
            ) from None
        payload = yaml.safe_load(text)
    else:
        payload = json.loads(text)
    spec = DatasetSpec.from_dict(payload)
    SCHEMAS.add(spec.name, lambda spec=spec: spec)
    return spec


def command_generate(args: argparse.Namespace) -> int:
    if not args.profile and not args.schema and not args.spec:
        raise SystemExit("give --profile, or --schema/--spec with --rows")

    schemas = _split(args.schema)
    for path in args.spec or []:
        try:
            schemas.append(_load_spec_file(path).name)
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
            raise SystemExit(f"cannot load spec {path.name}: {error}") from None

    if args.profile:
        profile = get_profile(args.profile)
        rows = args.rows if args.rows is not None else profile.rows
        schemas = schemas or list(profile.schemas)
        profile_dir = args.profile_dir or profile.name
    else:
        if args.rows is None:
            raise SystemExit("--rows is required without --profile")
        rows = args.rows
        profile_dir = args.profile_dir or "custom"

    try:
        for name in schemas:
            get_schema(name)
        request = RunRequest(
            schemas=schemas,
            rows=rows,
            formats=_split([args.formats]),
            profile=profile_dir,
            output_root=args.out or default_output_root(),
            seed=args.seed,
            options=WriterOptions(
                codec=args.codec,
                row_group_size=args.row_group_size,
                compress=args.compress,
                excel_overflow=args.excel_overflow,
            ),
            checksums=args.checksums,
            skip_existing=args.skip_existing,
        )
    except (KeyError, ValueError) as error:
        raise SystemExit(error.args[0]) from None

    print(
        f"{'plan' if args.dry_run else 'generating'}: {len(request.schemas)} schema(s) × "
        f"{len(request.formats)} format(s) at {request.rows:,} rows -> {request.output_root}"
    )

    if args.dry_run:
        total = 0
        for item, size in estimate(request):
            if item.skipped_reason:
                print(f"  skip  {item.format:<8} {item.schema:<10} — {item.skipped_reason}")
                continue
            total += size
            relative = item.path.relative_to(request.output_root)
            print(f"  plan  {item.format:<8} {item.schema:<10} ≈{human_size(size):>10}  {relative}")
        print(f"estimated total: ≈{human_size(total)} (measured from a {min(2000, rows):,}-row sample)")
        return 0

    entries = generate(request)
    print(f"done: {summarise(entries)}")
    print(f"manifest: {request.output_root / MARKDOWN_NAME}")
    return 0


def command_samples(args: argparse.Namespace) -> int:
    root = args.out or sample_output_root()
    request = sample_request(root=root, seed=args.seed, checksums=args.checksums)
    print(f"regenerating the committed sample corpus at {request.rows} rows -> {root}")
    entries = generate(request)
    print(f"done: {summarise(entries)}")
    print(f"manifest: {root / MARKDOWN_NAME}")
    print("review the diff before committing — these files are checked in.")
    return 0


def command_corpus(args: argparse.Namespace) -> int:
    if args.count < 1:
        raise SystemExit("--count must be at least 1")
    out = args.out.resolve()
    if find_repo_root(out):
        raise SystemExit(f"--out {out} is inside a git checkout; choose a directory outside the repository")
    try:
        scale = args.scale or ("ci" if args.family in SCALED else None)
        digest = write_corpus(args.family, args.seed, args.count, out, scale)
    except (FileExistsError, ValueError) as error:
        raise SystemExit(str(error)) from None
    tier = f" scale {scale}" if scale else ""
    print(f"corpus {args.family} seed {args.seed} count {args.count}{tier} digest {digest}")
    return 0


def command_manifest(args: argparse.Namespace) -> int:
    root = args.out or default_output_root()
    index = ManifestIndex.load(root)
    if not index.entries:
        print(f"no recorded datasets under {root}")
    dropped = index.prune_missing()
    for path in dropped:
        print(f"  pruned {path} (file no longer exists)")
    markdown, machine = index.write_all()
    print(f"wrote {markdown} and {machine} ({len(index.entries)} files)")
    return 0


def command_list(args: argparse.Namespace) -> int:
    if args.json:
        payload = {
            "profiles": {
                name: {
                    "rows": profile.rows,
                    "schemas": list(profile.schemas),
                    "description": profile.description,
                }
                for name, profile in PROFILES.items()
            },
            "schemas": {name: get_schema(name).to_dict() for name in SCHEMAS.names()},
            "formats": {
                name: {
                    "extension": get_writer(name).extension,
                    "supports_nested": get_writer(name).supports_nested,
                    "max_rows": get_writer(name).max_rows,
                    "description": get_writer(name).description,
                }
                for name in WRITERS.names()
            },
            "column_types": COLUMNS.names(),
            "distributions": DISTRIBUTIONS.names(),
        }
        print(json.dumps(payload, indent=2))
        return 0

    print("Profiles")
    for name, profile in PROFILES.items():
        print(f"  {name:<8} {profile.rows:>12,} rows  schemas: {', '.join(profile.schemas)}")
        print(f"           {profile.description}")
    print("\nSchemas")
    for name in SCHEMAS.names():
        spec = get_schema(name)
        limit = f" (formats: {', '.join(sorted(spec.formats))})" if spec.formats else ""
        print(f"  {name:<12} {len(spec.columns):>3} columns{limit}")
        print(f"               {spec.description}")
    print("\nFormats")
    for name in WRITERS.names():
        writer = get_writer(name)
        flags = []
        if writer.supports_nested:
            flags.append("nested")
        if writer.supports_compression:
            flags.append("compressible")
        if writer.max_rows:
            flags.append(f"max {writer.max_rows:,} rows")
        print(f"  {name:<8} {writer.extension:<9} {', '.join(flags)}")
    print("\nColumn types:  " + ", ".join(COLUMNS.names()))
    print("Distributions: " + ", ".join(DISTRIBUTIONS.names()))
    return 0


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command == "generate":
        return command_generate(args)
    if args.command == "samples":
        return command_samples(args)
    if args.command == "corpus":
        return command_corpus(args)
    if args.command == "manifest":
        return command_manifest(args)
    return command_list(args)
