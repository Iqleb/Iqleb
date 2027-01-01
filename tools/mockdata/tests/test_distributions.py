from __future__ import annotations

import numpy as np
import pytest

from mockdata import DISTRIBUTIONS, draw


def rng(seed: int = 11) -> np.random.Generator:
    return np.random.default_rng(seed)


@pytest.mark.parametrize("name", DISTRIBUTIONS.names())
def test_every_distribution_draws_the_requested_count(name):
    values = np.asarray(draw(name, rng(), 5_000))
    assert values.shape == (5_000,)
    assert values.dtype.kind in "if"
    assert not np.isnan(values).any()


def test_poisson_draws_non_negative_integer_counts():
    values = np.asarray(draw("poisson", rng(), 10_000, {"lam": 3.0}))
    assert (values >= 0).all()
    assert len(set(values)) < len(values)


def test_zipf_is_heavy_tailed_and_never_below_one():
    values = np.asarray(draw("zipf", rng(), 10_000, {"a": 1.5}))
    assert values.min() >= 1
    assert values.max() > 100


def test_an_unknown_parameter_is_a_loud_spec_error():
    with pytest.raises(TypeError, match="distribution 'normal'"):
        draw("normal", rng(), 10, {"mnean": 1.0})


def test_an_unknown_distribution_names_the_known_ones():
    with pytest.raises(KeyError, match="poisson"):
        draw("gamma", rng(), 10)
