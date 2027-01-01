from __future__ import annotations

import dataclasses
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
from typing import Any, ClassVar, Mapping, Sequence

import numpy as np
import pyarrow as pa
import pyarrow.compute as pc

from .distributions import draw
from .registry import Registry

COLUMNS: Registry = Registry("column type")

WORDS = (
    "amber", "basalt", "cobalt", "dune", "ember", "fjord", "granite", "harbor",
    "indigo", "juniper", "krill", "lagoon", "meadow", "nimbus", "onyx",
    "prairie", "quartz", "reef", "sable", "tundra", "verdant", "willow",
    "zephyr", "cinder", "delta", "estuary", "flint", "glacier", "hollow",
    "isthmus", "kestrel", "lichen", "marsh", "nettle", "obsidian", "pumice",
)
FIRST_NAMES = (
    "Amina", "Bilal", "Carmen", "Dmitri", "Elif", "Farid", "Greta", "Hiroshi",
    "Ingrid", "Jonas", "Kaori", "Layla", "Mateo", "Nadia", "Omar", "Priya",
    "Rania", "Soren", "Tariq", "Ursula", "Viktor", "Wafa", "Yusuf", "Zara",
)
LAST_NAMES = (
    "Achterberg", "Bakker", "Costa", "Delacroix", "Eriksen", "Fontaine",
    "Gallagher", "Haddad", "Ivanov", "Jensen", "Kowalski", "Lindqvist",
    "Moreau", "Nakamura", "Okafor", "Petrov", "Quintero", "Rossi", "Silva",
    "Tanaka", "Ueda", "Vargas", "Weber", "Zielinski",
)
DOMAINS = ("example.com", "example.org", "test.invalid", "mail.example", "corp.example")

_INT_TYPES = {8: pa.int8(), 16: pa.int16(), 32: pa.int32(), 64: pa.int64()}
_FLOAT_TYPES = {32: pa.float32(), 64: pa.float64()}

_FLOAT_MAX_I64 = float(2**63 - 2048)
_FLOAT_MIN_I64 = float(-(2**63))


@dataclass(frozen=True)
class ColumnSpec:
    name: str
    null_pct: float = 0.0
    description: str = ""

    kind: ClassVar[str] = "abstract"

    def __post_init__(self) -> None:
        if not 0.0 <= self.null_pct <= 1.0:
            raise ValueError(
                f"column {self.name!r}: null_pct must be in 0.0..1.0, got {self.null_pct}"
            )

    def arrow_type(self) -> pa.DataType:
        raise NotImplementedError

    def values(self, rng: np.random.Generator, n: int, offset: int) -> Any:
        raise NotImplementedError

    def build(self, rng: np.random.Generator, n: int, offset: int = 0) -> pa.Array:
        array = self.values(rng, n, offset)
        if not isinstance(array, pa.Array):
            array = pa.array(array, type=self.arrow_type())
        elif array.type != self.arrow_type():
            array = array.cast(self.arrow_type())
        if self.null_pct <= 0.0:
            return array
        mask = rng.random(n) < self.null_pct
        if not mask.any():
            return array
        return pc.if_else(pa.array(mask), pa.nulls(n, array.type), array)

    def parameters(self) -> dict[str, Any]:
        common = {"name", "null_pct", "description"}
        out: dict[str, Any] = {}
        for f in dataclasses.fields(self):
            if f.name in common:
                continue
            value = getattr(self, f.name)
            if value is None or value == () or value == {}:
                continue
            if f.default is not dataclasses.MISSING and value == f.default:
                continue
            out[f.name] = value
        return out

    def summary(self) -> str:
        if self.description:
            return self.description
        bits = []
        for key, value in self.parameters().items():
            if isinstance(value, (tuple, list)) and len(value) > 6:
                bits.append(f"{key}={len(value)} values")
            elif isinstance(value, ColumnSpec):
                bits.append(f"{key}={value.kind}")
            elif isinstance(value, (tuple, list)) and value and isinstance(value[0], ColumnSpec):
                bits.append(f"{key}=" + "/".join(v.name for v in value))
            else:
                bits.append(f"{key}={value}")
        return f"{self.kind}" + (f" ({', '.join(bits)})" if bits else "")

    def to_dict(self) -> dict[str, Any]:
        out: dict[str, Any] = {"type": self.kind}
        for f in dataclasses.fields(self):
            out[f.name] = _encode(getattr(self, f.name))
        return out


def _encode(value: Any) -> Any:
    if isinstance(value, ColumnSpec):
        return value.to_dict()
    if isinstance(value, (tuple, list)):
        return [_encode(v) for v in value]
    if isinstance(value, np.generic):
        return value.item()
    return value


def column_from_dict(payload: Mapping[str, Any]) -> ColumnSpec:
    data = dict(payload)
    try:
        kind = data.pop("type")
    except KeyError:
        raise ValueError(f"column spec is missing a 'type' key: {payload!r}") from None
    cls = COLUMNS[kind]
    known = {f.name for f in dataclasses.fields(cls)}
    unknown = set(data) - known
    if unknown:
        raise ValueError(
            f"column type {kind!r} has no setting(s) {sorted(unknown)}; "
            f"known: {sorted(known)}"
        )
    kwargs: dict[str, Any] = {}
    for key, value in data.items():
        if key == "item" and isinstance(value, Mapping):
            kwargs[key] = column_from_dict(value)
        elif key == "fields":
            kwargs[key] = tuple(column_from_dict(v) for v in value)
        elif isinstance(value, list):
            kwargs[key] = tuple(value)
        else:
            kwargs[key] = value
    return cls(**kwargs)


@COLUMNS.register("integer")
@dataclass(frozen=True)
class IntegerColumn(ColumnSpec):
    low: int = 0
    high: int = 1_000
    distribution: str = "uniform"
    dist_params: Mapping[str, float] | None = None
    bits: int = 64

    kind: ClassVar[str] = "integer"

    def arrow_type(self) -> pa.DataType:
        return _INT_TYPES[self.bits]

    def values(self, rng, n, offset):
        if self.distribution == "uniform":
            return rng.integers(self.low, self.high + 1, n)
        raw = draw(self.distribution, rng, n, dict(self.dist_params or {}))
        return np.clip(np.rint(raw), self.low, self.high).astype(np.int64)


@COLUMNS.register("sequential")
@dataclass(frozen=True)
class SequentialColumn(ColumnSpec):
    start: int = 0
    step: int = 1
    bits: int = 64

    kind: ClassVar[str] = "sequential"

    def arrow_type(self) -> pa.DataType:
        return _INT_TYPES[self.bits]

    def values(self, rng, n, offset):
        first = self.start + offset * self.step
        return np.arange(first, first + n * self.step, self.step, dtype=np.int64)


@COLUMNS.register("float")
@dataclass(frozen=True)
class FloatColumn(ColumnSpec):
    distribution: str = "uniform"
    dist_params: Mapping[str, float] | None = None
    low: float | None = None
    high: float | None = None
    decimals: int | None = None
    bits: int = 64

    kind: ClassVar[str] = "float"

    def arrow_type(self) -> pa.DataType:
        return _FLOAT_TYPES[self.bits]

    def values(self, rng, n, offset):
        params = dict(self.dist_params or {})
        if self.distribution == "uniform" and not params:
            if self.low is not None:
                params["low"] = self.low
            if self.high is not None:
                params["high"] = self.high
        raw = np.asarray(draw(self.distribution, rng, n, params), dtype=np.float64)
        if self.low is not None or self.high is not None:
            raw = np.clip(raw, self.low, self.high)
        if self.decimals is not None:
            raw = np.round(raw, self.decimals)
        return raw


@COLUMNS.register("decimal128")
@dataclass(frozen=True)
class DecimalColumn(ColumnSpec):
    precision: int = 18
    scale: int = 2
    low: str | int | float = "0"
    high: str | int | float = "10000"
    distribution: str = "uniform"
    dist_params: Mapping[str, float] | None = None

    kind: ClassVar[str] = "decimal128"

    MAX_PRECISION: ClassVar[int] = 38

    def __post_init__(self) -> None:
        super().__post_init__()
        if not 1 <= self.precision <= self.MAX_PRECISION:
            raise ValueError(
                f"column {self.name!r}: precision must be in 1..{self.MAX_PRECISION}, "
                f"got {self.precision}"
            )
        if not 0 <= self.scale <= self.precision:
            raise ValueError(
                f"column {self.name!r}: scale must be in 0..{self.precision}, got {self.scale}"
            )
        low, high = self._unscaled_bounds()
        if low > high:
            raise ValueError(
                f"column {self.name!r}: high {self.high} precedes low {self.low}"
            )
        limit = 10**self.precision
        for bound, raw in ((low, self.low), (high, self.high)):
            if abs(bound) >= limit:
                raise ValueError(
                    f"column {self.name!r}: {raw} needs more than {self.precision} "
                    f"digits at scale {self.scale}"
                )
        if not (-(2**63) <= low and high < 2**63):
            raise ValueError(
                f"column {self.name!r}: {self.low}..{self.high} at scale {self.scale} "
                "exceeds the int64 range this column draws from"
            )

    def arrow_type(self) -> pa.DataType:
        return pa.decimal128(self.precision, self.scale)

    def values(self, rng, n, offset):
        low, high = self._unscaled_bounds()
        if self.distribution == "uniform" and not self.dist_params:
            unscaled = rng.integers(low, high + 1, n)
        else:
            raw = np.asarray(draw(self.distribution, rng, n, dict(self.dist_params or {})))
            scaled = np.clip(np.rint(raw * float(10**self.scale)), _FLOAT_MIN_I64, _FLOAT_MAX_I64)
            unscaled = np.clip(scaled.astype(np.int64), low, high)
        return _decimal128_array(unscaled.astype(np.int64), self.arrow_type())

    def _unscaled_bounds(self) -> tuple[int, int]:
        return (self._unscaled(self.low), self._unscaled(self.high))

    def _unscaled(self, bound: str | int | float) -> int:
        try:
            value = Decimal(str(bound))
        except InvalidOperation:
            raise ValueError(f"column {self.name!r}: {bound!r} is not a number") from None
        if not value.is_finite():
            raise ValueError(f"column {self.name!r}: bound {bound!r} is not finite")
        shifted = value.scaleb(self.scale)
        if shifted != shifted.to_integral_value():
            raise ValueError(
                f"column {self.name!r}: bound {bound!r} has more than {self.scale} "
                "decimal place(s)"
            )
        return int(shifted)


def _decimal128_array(unscaled: np.ndarray, dtype: pa.DataType) -> pa.Array:
    words = np.empty((len(unscaled), 2), dtype="<i8")
    words[:, 0] = unscaled
    words[:, 1] = unscaled >> 63
    return pa.Array.from_buffers(dtype, len(unscaled), [None, pa.py_buffer(words.tobytes())])


@COLUMNS.register("boolean")
@dataclass(frozen=True)
class BooleanColumn(ColumnSpec):
    true_pct: float = 0.5

    kind: ClassVar[str] = "boolean"

    def arrow_type(self) -> pa.DataType:
        return pa.bool_()

    def values(self, rng, n, offset):
        return rng.random(n) < self.true_pct


@COLUMNS.register("categorical")
@dataclass(frozen=True)
class CategoricalColumn(ColumnSpec):
    categories: Sequence[str] = ()
    weights: Sequence[float] | None = None
    dictionary: bool = False

    kind: ClassVar[str] = "categorical"

    def __post_init__(self) -> None:
        super().__post_init__()
        if not self.categories:
            raise ValueError(f"column {self.name!r}: categorical needs at least one category")
        if self.weights is not None and len(self.weights) != len(self.categories):
            raise ValueError(
                f"column {self.name!r}: {len(self.weights)} weights for "
                f"{len(self.categories)} categories"
            )

    def arrow_type(self) -> pa.DataType:
        return pa.dictionary(pa.int32(), pa.string()) if self.dictionary else pa.string()

    def values(self, rng, n, offset):
        probabilities = None
        if self.weights is not None:
            weights = np.asarray(self.weights, dtype=np.float64)
            probabilities = weights / weights.sum()
        indices = rng.choice(len(self.categories), size=n, p=probabilities)
        if self.dictionary:
            return pa.DictionaryArray.from_arrays(
                pa.array(indices.astype(np.int32)), pa.array(list(self.categories))
            )
        return np.asarray(self.categories, dtype=object)[indices]


@COLUMNS.register("string")
@dataclass(frozen=True)
class StringColumn(ColumnSpec):
    mode: str = "word"
    min_words: int = 3
    max_words: int = 8
    length: int = 12
    pattern: str = "{word}-{index:06d}"

    kind: ClassVar[str] = "string"

    def arrow_type(self) -> pa.DataType:
        return pa.string()

    def values(self, rng, n, offset):
        words = np.asarray(WORDS, dtype=object)
        if self.mode == "word":
            return words[rng.integers(0, len(WORDS), n)]
        if self.mode == "sentence":
            return _sentences(rng, n, words, self.min_words, self.max_words)
        if self.mode == "name":
            first = np.asarray(FIRST_NAMES, dtype=object)[rng.integers(0, len(FIRST_NAMES), n)]
            last = np.asarray(LAST_NAMES, dtype=object)[rng.integers(0, len(LAST_NAMES), n)]
            return _join(first, " ", last)
        if self.mode == "email":
            first = np.asarray([f.lower() for f in FIRST_NAMES], dtype=object)[
                rng.integers(0, len(FIRST_NAMES), n)
            ]
            last = np.asarray([l.lower() for l in LAST_NAMES], dtype=object)[
                rng.integers(0, len(LAST_NAMES), n)
            ]
            digits = rng.integers(0, 1000, n).astype(str).astype(object)
            domain = np.asarray(DOMAINS, dtype=object)[rng.integers(0, len(DOMAINS), n)]
            local = _join(_join(first, ".", last), "", digits)
            return _join(local, "@", domain)
        if self.mode == "token":
            alphabet = np.frombuffer(b"0123456789abcdef", dtype="S1")
            picks = alphabet[rng.integers(0, 16, (n, self.length))]
            return [row.tobytes().decode() for row in picks]
        if self.mode == "pattern":
            picks = [WORDS[i] for i in rng.integers(0, len(WORDS), n)]
            return [
                self.pattern.format(index=offset + i, word=picks[i], n=n) for i in range(n)
            ]
        raise ValueError(
            f"column {self.name!r}: unknown string mode {self.mode!r}; "
            "known: word, sentence, name, email, token, pattern"
        )


def _join(left: np.ndarray, separator: str, right: np.ndarray) -> np.ndarray:
    if separator:
        return np.array([f"{a}{separator}{b}" for a, b in zip(left, right)], dtype=object)
    return np.array([f"{a}{b}" for a, b in zip(left, right)], dtype=object)


def _sentences(rng, n: int, words: np.ndarray, low: int, high: int) -> np.ndarray:
    lengths = rng.integers(low, high + 1, n)
    picks = words[rng.integers(0, len(words), (n, high))]
    return np.array(
        [" ".join(row[:k]) for row, k in zip(picks, lengths)],
        dtype=object,
    )


@COLUMNS.register("uuid")
@dataclass(frozen=True)
class UuidColumn(ColumnSpec):
    kind: ClassVar[str] = "uuid"

    def arrow_type(self) -> pa.DataType:
        return pa.string()

    def values(self, rng, n, offset):
        raw = rng.integers(0, 256, size=(n, 16), dtype=np.uint8)
        raw[:, 6] = (raw[:, 6] & 0x0F) | 0x40
        raw[:, 8] = (raw[:, 8] & 0x3F) | 0x80
        hexed = raw.tobytes().hex()
        return [
            f"{h[0:8]}-{h[8:12]}-{h[12:16]}-{h[16:20]}-{h[20:32]}"
            for h in (hexed[i : i + 32] for i in range(0, len(hexed), 32))
        ]


@COLUMNS.register("date")
@dataclass(frozen=True)
class DateColumn(ColumnSpec):
    start: str = "2019-01-01"
    end: str = "2026-07-31"

    kind: ClassVar[str] = "date"

    def arrow_type(self) -> pa.DataType:
        return pa.date32()

    def values(self, rng, n, offset):
        first = np.datetime64(self.start, "D").astype("int64")
        last = np.datetime64(self.end, "D").astype("int64")
        if last < first:
            raise ValueError(f"column {self.name!r}: end {self.end} precedes start {self.start}")
        days = rng.integers(first, last + 1, n)
        return days.astype("datetime64[D]")


@COLUMNS.register("timestamp")
@dataclass(frozen=True)
class TimestampColumn(ColumnSpec):
    start: str = "2024-01-01T00:00:00"
    end: str = "2026-07-31T23:59:59"
    unit: str = "us"
    monotonic: bool = False
    step_seconds: float = 1.0

    kind: ClassVar[str] = "timestamp"

    def arrow_type(self) -> pa.DataType:
        return pa.timestamp(self.unit)

    def values(self, rng, n, offset):
        scale = {"s": 1, "ms": 1_000, "us": 1_000_000, "ns": 1_000_000_000}[self.unit]
        first = np.datetime64(self.start, self.unit).astype("int64")
        if self.monotonic:
            step = int(self.step_seconds * scale)
            base = first + (offset + np.arange(n, dtype=np.int64)) * step
            jitter = rng.integers(0, max(step, 1), n)
            ticks = base + jitter
        else:
            last = np.datetime64(self.end, self.unit).astype("int64")
            ticks = rng.integers(first, last + 1, n)
        return ticks.astype(f"datetime64[{self.unit}]")


@COLUMNS.register("struct")
@dataclass(frozen=True)
class StructColumn(ColumnSpec):
    fields: Sequence[ColumnSpec] = ()

    kind: ClassVar[str] = "struct"

    def __post_init__(self) -> None:
        super().__post_init__()
        if not self.fields:
            raise ValueError(f"column {self.name!r}: struct needs at least one field")

    def arrow_type(self) -> pa.DataType:
        return pa.struct([(f.name, f.arrow_type()) for f in self.fields])

    def values(self, rng, n, offset):
        children = [f.build(rng, n, offset) for f in self.fields]
        return pa.StructArray.from_arrays(children, [f.name for f in self.fields])


@COLUMNS.register("list")
@dataclass(frozen=True)
class ListColumn(ColumnSpec):
    item: ColumnSpec | None = None
    min_len: int = 0
    max_len: int = 3

    kind: ClassVar[str] = "list"

    def __post_init__(self) -> None:
        super().__post_init__()
        if self.item is None:
            raise ValueError(f"column {self.name!r}: list needs an item column")

    def arrow_type(self) -> pa.DataType:
        return pa.list_(self.item.arrow_type())

    def values(self, rng, n, offset):
        lengths = rng.integers(self.min_len, self.max_len + 1, n)
        child = self.item.build(rng, int(lengths.sum()), offset)
        offsets = np.concatenate(([0], np.cumsum(lengths))).astype(np.int32)
        return pa.ListArray.from_arrays(pa.array(offsets, type=pa.int32()), child)
