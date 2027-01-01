from __future__ import annotations

import random

from . import Member, derive, per_index

KINDS = ("prose", "markup", "names")
WORDS = ("alpha", "bravo", "charlie", "delta", "echo", "مرحبا", "日本語")
MARKUP = ("*{}*", "**{}**", "``{}``", "`{}`", ":emphasis:`{}`", "{}")
JOINERS = (" ", " ", "-", ".", "_", "+", ":")
TARGET = "https://example.com/"


def words(rng: random.Random, count: int, joiners: tuple[str, ...]) -> str:
    text = rng.choice(WORDS)
    for _ in range(count - 1):
        text += rng.choice(joiners) + rng.choice(WORDS)
    return text


def paragraph(rng: random.Random, kind: str) -> str:
    if kind == "prose":
        return words(rng, rng.randint(5, 60), JOINERS)
    if kind == "markup":
        return " ".join(rng.choice(MARKUP).format(rng.choice(WORDS)) for _ in range(rng.randint(5, 40)))
    return " ".join(
        words(rng, rng.randint(1, 30), JOINERS[2:]) + rng.choice(("", "_", "__")) for _ in range(rng.randint(2, 12))
    )


@per_index("rst-reader")
def rst_reader_file(seed: int, index: int) -> Member:
    rng = derive(seed, "rst_reader", index)
    kind = KINDS[index % len(KINDS)]
    blocks = [paragraph(rng, kind) for _ in range(rng.randint(1, 20))]
    blocks += [f".. _{word}: {TARGET}{number}" for number, word in enumerate(rng.sample(WORDS, 3))]
    return f"rst_reader_{index:04d}_{kind}.rst", ("\n\n".join(blocks) + "\n").encode()
