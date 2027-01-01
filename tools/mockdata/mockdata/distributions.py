from __future__ import annotations

import numpy as np

from .registry import Registry

DISTRIBUTIONS: Registry = Registry("distribution")


@DISTRIBUTIONS.register("uniform")
def uniform(rng: np.random.Generator, size: int, *, low: float = 0.0, high: float = 1.0):
    return rng.uniform(low, high, size)


@DISTRIBUTIONS.register("normal")
def normal(rng: np.random.Generator, size: int, *, mean: float = 0.0, std: float = 1.0):
    return rng.normal(mean, std, size)


@DISTRIBUTIONS.register("lognormal")
def lognormal(rng: np.random.Generator, size: int, *, mean: float = 0.0, sigma: float = 1.0):
    return rng.lognormal(mean, sigma, size)


@DISTRIBUTIONS.register("exponential")
def exponential(rng: np.random.Generator, size: int, *, scale: float = 1.0):
    return rng.exponential(scale, size)


@DISTRIBUTIONS.register("zipf")
def zipf(rng: np.random.Generator, size: int, *, a: float = 2.0):
    return rng.zipf(a, size)


@DISTRIBUTIONS.register("poisson")
def poisson(rng: np.random.Generator, size: int, *, lam: float = 1.0):
    return rng.poisson(lam, size)


def draw(
    name: str,
    rng: np.random.Generator,
    size: int,
    params: dict | None = None,
) -> np.ndarray:
    try:
        return DISTRIBUTIONS[name](rng, size, **(params or {}))
    except TypeError as exc:
        raise TypeError(f"distribution {name!r}: {exc}") from None
