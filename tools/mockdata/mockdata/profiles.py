from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Profile:
    name: str
    rows: int
    schemas: tuple[str, ...]
    description: str


PROFILES: dict[str, Profile] = {
    "sample": Profile(
        name="sample",
        rows=10,
        schemas=("customers", "events", "sensors", "financials", "wide", "text_edge", "nested"),
        description=(
            "10 rows. The only corpus committed to the repository: every schema "
            "in every format, at a size a clone can carry and a human or an "
            "agent can read whole. Regenerate with `mockdata samples`."
        ),
    ),
    "small": Profile(
        name="small",
        rows=10_000,
        schemas=("customers", "events", "sensors", "financials", "wide", "text_edge", "nested"),
        description=(
            "10k rows. Every schema, every format — fast enough to regenerate "
            "on a whim and small enough to open by hand."
        ),
    ),
    "medium": Profile(
        name="medium",
        rows=1_000_000,
        schemas=("customers", "events", "sensors"),
        description=(
            "1M rows. Fits inside Excel's sheet limit, so every format holds "
            "the whole dataset — the largest scale at which the formats are "
            "directly comparable."
        ),
    ),
    "large": Profile(
        name="large",
        rows=10_000_000,
        schemas=("events",),
        description=(
            "10M rows of the narrow event schema. Past Excel's row ceiling, so "
            "the .xlsx is capped or sharded (see --excel-overflow); every other "
            "format holds all 10M."
        ),
    ),
}


def get_profile(name: str) -> Profile:
    try:
        return PROFILES[name]
    except KeyError:
        known = ", ".join(PROFILES)
        raise KeyError(f"unknown profile {name!r}; known: {known}") from None
