from __future__ import annotations

import pytest

from mockdata import (
    DataGenerator,
    DatasetSpec,
    IntegerColumn,
    StringColumn,
    UuidColumn,
    batch_rows_for,
    get_schema,
)
from mockdata.generator import MAX_BATCH_ROWS, MIN_BATCH_ROWS
from mockdata.schemas import SCHEMAS


def spec_of(*columns) -> DatasetSpec:
    return DatasetSpec(name="fixture", columns=columns)


def test_row_count_and_schema_match_the_request():
    generator = DataGenerator(spec=get_schema("customers"), rows=1_234)
    table = generator.table()
    assert table.num_rows == 1_234
    assert table.schema == generator.schema


def test_batches_are_full_until_the_last_one():
    generator = DataGenerator(spec=get_schema("events"), rows=250, batch_rows=100)
    assert [batch.num_rows for batch in generator.batches()] == [100, 100, 50]


def test_batch_size_is_derived_from_the_schema_width():
    narrow = DataGenerator(spec=get_schema("events"), rows=10)
    wide = DataGenerator(spec=get_schema("wide"), rows=10)
    assert wide.batch_rows < narrow.batch_rows
    assert batch_rows_for(8) == 131_072
    assert batch_rows_for(200) == 8_192
    assert batch_rows_for(10_000_000) == MIN_BATCH_ROWS
    assert batch_rows_for(1) == MAX_BATCH_ROWS


@pytest.mark.parametrize("schema_name", SCHEMAS.names())
def test_the_default_batch_size_is_the_only_one_a_caller_can_get(schema_name):
    spec = get_schema(schema_name)
    assert DataGenerator(spec=spec, rows=900).batch_rows == batch_rows_for(len(spec.columns))
    assert DataGenerator(spec=spec, rows=900).table().equals(
        DataGenerator(spec=spec, rows=900).table()
    )


def test_adding_a_column_leaves_the_others_untouched():
    before = DataGenerator(spec=spec_of(IntegerColumn("keep")), rows=200).table()
    after = DataGenerator(
        spec=spec_of(StringColumn("inserted_first"), IntegerColumn("keep")), rows=200
    ).table()
    assert before.column("keep").equals(after.column("keep"))


def test_two_schemas_do_not_share_values_for_a_shared_column_name():
    left = DataGenerator(spec=DatasetSpec("left", (UuidColumn("id"),)), rows=50).table()
    right = DataGenerator(spec=DatasetSpec("right", (UuidColumn("id"),)), rows=50).table()
    assert not left.column("id").equals(right.column("id"))


def test_a_batch_stays_bounded_however_many_rows_are_asked_for():
    generator = DataGenerator(spec=get_schema("events"), rows=10_000_000)
    stream = generator.batches()
    drawn = [next(stream) for _ in range(3)]
    assert {batch.num_rows for batch in drawn} == {generator.batch_rows}
    assert max(batch.nbytes for batch in drawn) < 64 * 1024 * 1024


def test_zero_rows_yields_no_batches():
    assert list(DataGenerator(spec=get_schema("events"), rows=0).batches()) == []


def test_invalid_batch_size_is_rejected():
    with pytest.raises(ValueError, match="batch_rows"):
        DataGenerator(spec=get_schema("events"), rows=10, batch_rows=0)


def test_negative_row_count_is_rejected():
    with pytest.raises(ValueError, match="rows must not be negative"):
        DataGenerator(spec=get_schema("events"), rows=-1)


def test_batch_size_for_a_columnless_schema_is_rejected():
    with pytest.raises(ValueError, match="at least one column"):
        batch_rows_for(0)


def test_duplicate_column_names_are_rejected():
    with pytest.raises(ValueError, match="repeats column name"):
        DatasetSpec(name="bad", columns=(IntegerColumn("x"), StringColumn("x")))


def test_a_schema_with_no_columns_is_rejected():
    with pytest.raises(ValueError, match="has no columns"):
        DatasetSpec(name="empty", columns=())


def test_schema_dict_round_trips():
    spec = get_schema("nested")
    assert DatasetSpec.from_dict(spec.to_dict()) == spec
