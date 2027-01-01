from __future__ import annotations

import functools
import hashlib
import importlib
import pkgutil
import random
from pathlib import Path
from typing import Callable, Iterator

from ..registry import Registry

Member = tuple[str, bytes]
Family = Callable[..., Iterator[Member]]

FAMILIES: Registry[Family] = Registry("corpus family")
SCALED: set[str] = set()
SCALES = ("ci", "nightly")


def derive(seed: int, *parts: object) -> random.Random:
    material = "\0".join(str(part) for part in (seed, *parts)).encode()
    return random.Random(int.from_bytes(hashlib.sha256(material).digest()[:8], "big"))


def per_index(name: str) -> Callable[[Callable[[int, int], Member]], Callable[[int, int], Member]]:
    def decorate(member: Callable[[int, int], Member]) -> Callable[[int, int], Member]:
        @FAMILIES.register(name)
        @functools.wraps(member)
        def generate(seed: int, count: int) -> Iterator[Member]:
            return (member(seed, index) for index in range(count))

        return member

    return decorate


def write_corpus(family: str, seed: int, count: int, out: Path, scale: str | None = None) -> str:
    generate = FAMILIES[family]
    if count < 1:
        raise ValueError("count must be at least 1")
    if scale is not None and family not in SCALED:
        raise ValueError(f"family {family!r} has no scale tiers")
    if scale is not None and scale not in SCALES:
        raise ValueError(f"scale must be one of {', '.join(SCALES)}")
    members = generate(seed, count, scale) if family in SCALED else generate(seed, count)
    if out.exists() and any(out.iterdir()):
        raise FileExistsError(f"{out} is not empty")
    out.mkdir(parents=True, exist_ok=True)
    records: dict[str, str] = {}
    for rel, data in members:
        if rel in records:
            raise ValueError(f"family {family!r} produced {rel!r} twice")
        target = out / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        records[rel] = hashlib.sha256(data).hexdigest()
    digest = hashlib.sha256()
    for rel in sorted(records):
        digest.update(f"{rel}\0{records[rel]}\n".encode())
    return digest.hexdigest()


for module in pkgutil.iter_modules(__path__):
    importlib.import_module(f"{__name__}.{module.name}")
