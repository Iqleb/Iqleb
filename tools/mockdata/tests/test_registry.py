from __future__ import annotations

import pytest

from mockdata.registry import Registry


def test_names_are_sorted_and_containment_works():
    reg = Registry("thing")
    reg.add("z", 1)
    reg.add("a", 2)
    assert reg.names() == ["a", "z"]
    assert "a" in reg
    assert "b" not in reg


def test_iteration_follows_the_sorted_order():
    reg = Registry("thing")
    reg.add("b", 1)
    reg.add("a", 2)
    assert list(reg) == ["a", "b"]


def test_a_second_registration_of_the_same_name_fails():
    reg = Registry("thing")
    reg.add("x", 1)
    with pytest.raises(ValueError, match="already registered"):
        reg.add("x", 2)


def test_an_unknown_name_reports_the_known_set():
    reg = Registry("thing")
    reg.add("only", 1)
    with pytest.raises(KeyError, match="only"):
        reg["missing"]


def test_an_empty_registry_says_so():
    with pytest.raises(KeyError, match="none registered"):
        Registry("thing")["missing"]
