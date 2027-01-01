from __future__ import annotations

from decimal import Decimal

import numpy as np
import pyarrow as pa
import pytest

from mockdata import (
    COLUMNS,
    BooleanColumn,
    CategoricalColumn,
    DateColumn,
    DecimalColumn,
    FloatColumn,
    IntegerColumn,
    ListColumn,
    SequentialColumn,
    StringColumn,
    StructColumn,
    TimestampColumn,
    UuidColumn,
    column_from_dict,
)
from mockdata.columns import ColumnSpec

SAMPLE = 50_000


def rng(seed: int = 1) -> np.random.Generator:
    return np.random.default_rng(seed)


def every_column() -> list[ColumnSpec]:
    return [
        IntegerColumn("i", low=-5, high=5),
        SequentialColumn("q", start=7, step=3),
        FloatColumn("f", low=0.0, high=1.0),
        DecimalColumn("dec", precision=12, scale=3, low="-5.500", high="5.500"),
        BooleanColumn("b"),
        CategoricalColumn("c", categories=("x", "y")),
        StringColumn("s", mode="word"),
        UuidColumn("u"),
        DateColumn("d"),
        TimestampColumn("t"),
        StructColumn("st", fields=(IntegerColumn("inner"),)),
        ListColumn("l", item=IntegerColumn("item")),
    ]


def test_every_registered_type_has_a_case():
    covered = {type(column).kind for column in every_column()}
    assert covered == set(COLUMNS.names())


@pytest.mark.parametrize("column", every_column(), ids=lambda c: c.name)
def test_built_array_matches_declared_type_and_length(column):
    array = column.build(rng(), 100, offset=0)
    assert array.type == column.arrow_type()
    assert len(array) == 100


@pytest.mark.parametrize("column", every_column(), ids=lambda c: c.name)
def test_to_dict_round_trips(column):
    assert column_from_dict(column.to_dict()) == column


def test_null_pct_is_honoured_within_tolerance():
    column = FloatColumn("f", null_pct=0.3)
    array = column.build(rng(), SAMPLE, 0)
    observed = array.null_count / SAMPLE
    assert 0.29 < observed < 0.31


def test_zero_null_pct_produces_no_nulls():
    assert IntegerColumn("i").build(rng(), SAMPLE, 0).null_count == 0


def test_nulls_are_applied_to_nested_columns_too():
    column = StructColumn("s", fields=(IntegerColumn("inner"),), null_pct=0.5)
    array = column.build(rng(), 2_000, 0)
    assert 0 < array.null_count < 2_000
    assert array.type == pa.struct([("inner", pa.int64())])


def test_categorical_weights_shape_the_output():
    column = CategoricalColumn("c", categories=("a", "b", "c"), weights=(70, 25, 5))
    values = column.build(rng(), SAMPLE, 0).to_pylist()
    share = {name: values.count(name) / SAMPLE for name in "abc"}
    assert abs(share["a"] - 0.70) < 0.01
    assert abs(share["b"] - 0.25) < 0.01
    assert abs(share["c"] - 0.05) < 0.01


def test_categorical_can_emit_a_dictionary_array():
    column = CategoricalColumn("c", categories=("a", "b"), dictionary=True)
    array = column.build(rng(), 100, 0)
    assert pa.types.is_dictionary(array.type)


def test_integer_bounds_are_inclusive_and_respected():
    array = IntegerColumn("i", low=3, high=5).build(rng(), SAMPLE, 0)
    values = set(array.to_pylist())
    assert values == {3, 4, 5}


def test_non_uniform_integers_stay_inside_their_bounds():
    column = IntegerColumn(
        "i", low=0, high=10, distribution="normal", dist_params={"mean": 5, "std": 50}
    )
    values = column.build(rng(), SAMPLE, 0).to_pylist()
    assert min(values) >= 0 and max(values) <= 10


def test_uniform_float_uses_low_and_high_as_bounds():
    values = FloatColumn("f", low=10.0, high=11.0).build(rng(), 1_000, 0).to_pylist()
    assert 10.0 <= min(values) and max(values) <= 11.0
    assert len(set(values)) > 100


def test_sequential_is_continuous_across_chunks():
    column = SequentialColumn("q", start=100, step=2)
    first = column.build(rng(), 5, offset=0).to_pylist()
    second = column.build(rng(), 5, offset=5).to_pylist()
    assert first == [100, 102, 104, 106, 108]
    assert second == [110, 112, 114, 116, 118]


def test_monotonic_timestamps_increase_across_chunks():
    column = TimestampColumn("t", start="2026-01-01T00:00:00", monotonic=True, step_seconds=1.0)
    values = column.build(rng(), 50, 0).to_pylist() + column.build(rng(), 50, 50).to_pylist()
    assert values == sorted(values)


def test_uuids_are_v4_shaped_and_reproducible():
    values = UuidColumn("u").build(rng(), 1_000, 0).to_pylist()
    assert len(set(values)) == 1_000
    assert all(len(v) == 36 and v[14] == "4" and v[19] in "89ab" for v in values)
    assert values == UuidColumn("u").build(rng(), 1_000, 0).to_pylist()


def test_string_pattern_uses_the_absolute_row_index():
    column = StringColumn("s", mode="pattern", pattern="SKU-{index:04d}")
    assert column.build(rng(), 2, offset=40).to_pylist() == ["SKU-0040", "SKU-0041"]


def test_string_token_mode_emits_hex_of_the_declared_length():
    column = StringColumn("s", mode="token", length=16)
    values = column.build(rng(), 200, 0).to_pylist()
    assert all(len(v) == 16 and all(c in "0123456789abcdef" for c in v) for v in values)


def test_unknown_string_mode_names_the_known_ones():
    with pytest.raises(ValueError, match="unknown string mode"):
        StringColumn("s", mode="nope").build(rng(), 5, 0)


def test_a_date_range_with_the_end_first_is_rejected():
    with pytest.raises(ValueError, match="precedes start"):
        DateColumn("d", start="2020-06-01", end="2020-01-01").build(rng(), 5, 0)


def test_categorical_needs_at_least_one_category():
    with pytest.raises(ValueError, match="at least one category"):
        CategoricalColumn("c", categories=())


def test_categorical_weights_must_match_the_category_count():
    with pytest.raises(ValueError, match="weights"):
        CategoricalColumn("c", categories=("a", "b"), weights=(1,))


def test_struct_needs_at_least_one_field():
    with pytest.raises(ValueError, match="at least one field"):
        StructColumn("s", fields=())


def test_list_needs_an_item_column():
    with pytest.raises(ValueError, match="item column"):
        ListColumn("l")


def test_dates_fall_inside_their_range():
    values = DateColumn("d", start="2020-01-01", end="2020-01-03").build(rng(), 500, 0).to_pylist()
    assert {v.isoformat() for v in values} <= {"2020-01-01", "2020-01-02", "2020-01-03"}


def test_list_lengths_stay_inside_their_bounds():
    column = ListColumn("l", item=IntegerColumn("item"), min_len=1, max_len=3)
    lengths = [len(v) for v in column.build(rng(), 500, 0).to_pylist()]
    assert min(lengths) >= 1 and max(lengths) <= 3


def test_bad_null_pct_is_rejected():
    with pytest.raises(ValueError, match="null_pct"):
        IntegerColumn("i", null_pct=1.5)


def test_unknown_column_type_names_the_known_ones():
    with pytest.raises(KeyError, match="integer"):
        column_from_dict({"type": "nonexistent"})


def test_unknown_setting_is_rejected_rather_than_ignored():
    with pytest.raises(ValueError, match="no setting"):
        column_from_dict({"type": "integer", "name": "i", "lowest": 3})


def test_decimal_declares_the_arrow_type_it_was_asked_for():
    column = DecimalColumn("d", precision=38, scale=6)
    assert column.arrow_type() == pa.decimal128(38, 6)


def test_decimal_values_are_exact_and_keep_their_scale():
    values = (
        DecimalColumn("d", precision=18, scale=2, low="1.00", high="9.99")
        .build(rng(), 500, 0)
        .to_pylist()
    )
    assert all(isinstance(v, Decimal) for v in values)
    assert all(-v.as_tuple().exponent == 2 for v in values)
    assert min(values) >= Decimal("1.00") and max(values) <= Decimal("9.99")


def test_decimal_bounds_are_inclusive():
    values = set(
        DecimalColumn("d", precision=5, scale=1, low="0.1", high="0.3")
        .build(rng(), SAMPLE, 0)
        .to_pylist()
    )
    assert values == {Decimal("0.1"), Decimal("0.2"), Decimal("0.3")}


def test_decimal_spans_the_full_int64_draw_without_wrapping():
    low, high = "-92233720368.54775807", "92233720368.54775807"
    values = (
        DecimalColumn("d", precision=38, scale=8, low=low, high=high)
        .build(rng(), 5_000, 0)
        .to_pylist()
    )
    assert min(values) >= Decimal(low) and max(values) <= Decimal(high)
    assert any(v < 0 for v in values) and any(v > 0 for v in values)


def test_decimal_scale_zero_holds_whole_numbers():
    values = (
        DecimalColumn("d", precision=9, scale=0, low="10", high="99")
        .build(rng(), 500, 0)
        .to_pylist()
    )
    assert all(v.as_tuple().exponent == 0 for v in values)
    assert min(values) >= Decimal(10) and max(values) <= Decimal(99)


def test_a_non_uniform_draw_at_the_int64_edge_does_not_wrap():
    column = DecimalColumn(
        "d",
        precision=38,
        scale=0,
        low="0",
        high=str(2**63 - 1),
        distribution="lognormal",
        dist_params={"mean": 60.0, "sigma": 0.1},
    )
    values = column.build(rng(), 2_000, 0).to_pylist()
    assert min(values) >= 0
    assert max(values) <= Decimal(2**63 - 1)


def test_decimal_accepts_a_non_uniform_distribution_and_stays_in_bounds():
    column = DecimalColumn(
        "d",
        precision=18,
        scale=2,
        low="0.00",
        high="100.00",
        distribution="lognormal",
        dist_params={"mean": 4.0, "sigma": 1.0},
    )
    values = column.build(rng(), SAMPLE, 0).to_pylist()
    assert min(values) >= Decimal("0.00") and max(values) <= Decimal("100.00")
    assert all(-v.as_tuple().exponent == 2 for v in values)


def test_decimal_nulls_are_applied():
    array = DecimalColumn("d", precision=18, scale=2, null_pct=0.3).build(rng(), SAMPLE, 0)
    assert 0.29 < array.null_count / SAMPLE < 0.31
    assert array.type == pa.decimal128(18, 2)


def test_decimal_accepts_numeric_bounds_as_well_as_strings():
    assert DecimalColumn("d", precision=9, scale=0, low=0, high=5)._unscaled_bounds() == (0, 5)
    assert DecimalColumn("d", precision=9, scale=2, low=0.5, high=1.5)._unscaled_bounds() == (
        50,
        150,
    )


def test_decimal_builds_an_empty_chunk():
    assert len(DecimalColumn("d").build(rng(), 0, 0)) == 0


def test_a_bound_finer_than_the_scale_is_rejected():
    with pytest.raises(ValueError, match="decimal place"):
        DecimalColumn("d", precision=18, scale=2, low="0.001", high="9.99")


def test_a_bound_wider_than_the_precision_is_rejected():
    with pytest.raises(ValueError, match="more than 4 digits"):
        DecimalColumn("d", precision=4, scale=2, low="0.00", high="1000.00")


def test_a_reversed_decimal_range_is_rejected():
    with pytest.raises(ValueError, match="precedes low"):
        DecimalColumn("d", precision=18, scale=2, low="9.00", high="1.00")


def test_a_precision_arrow_cannot_hold_is_rejected():
    with pytest.raises(ValueError, match=r"precision must be in 1\.\.38"):
        DecimalColumn("d", precision=39, scale=2)


def test_a_scale_larger_than_the_precision_is_rejected():
    with pytest.raises(ValueError, match=r"scale must be in 0\.\.2"):
        DecimalColumn("d", precision=2, scale=3)


def test_a_range_past_the_int64_draw_is_rejected_rather_than_wrapped():
    with pytest.raises(ValueError, match="exceeds the int64 range"):
        DecimalColumn("d", precision=38, scale=0, low="0", high="9300000000000000000")


def test_a_bound_that_is_not_a_number_is_rejected():
    with pytest.raises(ValueError, match="not a number"):
        DecimalColumn("d", low="tuesday")


def test_a_non_finite_bound_is_rejected():
    with pytest.raises(ValueError, match="not finite"):
        DecimalColumn("d", high="Infinity")


def test_summary_omits_settings_left_at_their_default():
    summary = StringColumn("s", mode="email").summary()
    assert "mode=email" in summary
    assert "pattern" not in summary
