from __future__ import annotations

import pytest

from mockdata import PROFILES, get_profile


def test_every_profile_has_rows_and_schemas():
    assert set(PROFILES) == {"sample", "small", "medium", "large"}
    for name, profile in PROFILES.items():
        assert profile.rows > 0
        assert profile.schemas
        assert profile.name == name


def test_get_profile_returns_the_named_profile():
    assert get_profile("large").rows == 10_000_000
    assert get_profile("sample").rows == 10


def test_an_unknown_profile_names_the_known_ones():
    with pytest.raises(KeyError, match="small"):
        get_profile("gigantic")


def test_the_committed_profile_carries_every_built_in_schema():
    expected = {
        "customers",
        "events",
        "sensors",
        "financials",
        "wide",
        "text_edge",
        "nested",
    }
    assert set(get_profile("sample").schemas) == expected
    assert set(get_profile("small").schemas) == expected
