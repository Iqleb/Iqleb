# Nested-to-flat rendering

This page describes how Iqleb turns a struct, list or map column into JSON text: which columns become text and where, what the renderer guarantees, and what bounds the memory it uses. It also covers the one nested shape that Parquet output cannot hold.

A flat destination (CSV, TSV, PSV, delimited text, XLSX or ODS) has no cell shape for a struct, list or map, so Iqleb writes the JSON text of each value. One renderer produces that text. It is called from two places:

- the reader, for a column that holds a leaf Iqleb does not carry
- the writer side, for a column that stayed nested

Measurements of both paths are in [`conversion-baselines/nested-fallback.md`](conversion-baselines/nested-fallback.md#nested-fallback-paths). Its fallback figures are for a build that rendered the fallback through arrow-json, not through the renderer described here.

## Which path a column takes

The Parquet and Arrow IPC readers plan a `Normalize` for each column before any batch is read. The ORC reader uses the Parquet plan.

| Plan for a nested column | When | Result |
| --- | --- | --- |
| `Normalize::Keep` or `Normalize::Cast` | The nested type normalizes to a canonical nested type that Iqleb carries end to end | The column stays nested through the reader. If the destination is flat, it reaches the writer-side flatten. |
| `Normalize::NestedToJson` | The nested type does not normalize | The column becomes `Utf8` in the reader, before the pipeline sees it. This is the compatibility fallback. Every destination gets JSON text, Parquet and Arrow IPC included. |

### Leaves that stay nested

`nested_leaf_target` decides whether a leaf normalizes:

| Leaf | Becomes |
| --- | --- |
| `Int64`, `UInt64`, `Float64`, `Utf8`, `Boolean`, `Date32`, `Binary`, microsecond `Timestamp` without a time zone | Unchanged |
| Narrower integers, signed or unsigned | `Int64` |
| `Float16`, `Float32` | `Float64` |
| The other string layouts | `Utf8` |
| The other binary layouts | `Binary` |
| `Date64` | `Date32` |
| Other timestamps, in any unit, with or without a time zone | Microsecond `Timestamp` without a time zone. A zone is dropped and the value is the UTC instant. |
| `Null` | `Utf8` |

`FixedSizeList` and `LargeList` columns become `List` in both readers, with no note.

### Leaves that force the fallback

Every other leaf returns `None`, and one such leaf anywhere inside the column sends the whole column down the fallback. In practice these are:

- `Decimal32` through `Decimal256`, `Time32`, `Time64`, `Duration` and `Interval` leaves
- dictionary-encoded and run-end-encoded children
- list-view children whose items do not normalize

Each column that takes the fallback is named in the conversion's `Changed column types` note, with the leaf types that forced it. Examples are `prices nested -> JSON text (decimal128(10, 2))` and `tags nested -> JSON text (dictionary)`. The ORC reader adds the same note. See the [column type policy](../reference/formats/tabular/parquet-arrow.md#column-type-policy).

### Dictionary and run-end-encoded children

A dictionary leaf, such as a list of dictionary-encoded strings, has no arm in `nested_leaf_target`. In the Arrow IPC reader it therefore takes the fallback although its values are plain strings. Only a flat dictionary column is unwrapped to its value type.

The Parquet reader decodes a dictionary leaf (`without_dictionaries`) before it plans the column. A list, struct or map of dictionary-encoded strings read from Parquet therefore keeps its structure with `string` leaves and adds no note. The values are the same in both readers.

The Arrow IPC reader plans a top-level run-end-encoded column as its value type, the way it plans a dictionary-encoded one. The Parquet reader never sees such a column: arrow-rs writes a run-end-encoded column to Parquet as its values and records no run-end type in the file, so it reads back as the value type.

### List views

A list-view column (`ListView`, `LargeListView`) whose items the reader can normalize is cast to a `List` of those items, like a `List` or `LargeList`. A view whose items cannot be normalized takes the fallback and becomes JSON text. The Parquet reader does this at the top level and inside a struct, list or map.

Before the cast, the Parquet reader charges the items that the slots select: 8 bytes of index for each item, plus the child buffers once for each time a slot range repeats them. The total for the batch is checked against one eighth of the [memory share](../reference/formats/tabular/parquet-arrow.md#conversion-memory), held between 64 MiB and 1 GiB. A batch whose total passes that limit is refused as `needs-memory`, naming the largest view column.

### Columns refused while planning

- A union anywhere inside the column is refused with the reader's own error naming the column, as a top-level union is: `unsupported-parquet-column` from the Parquet reader, `unsupported-arrow-column` from the ORC and Arrow IPC readers. The renderer has no JSON form for a union. The refusal applies even to a file with no rows.
- A nested Parquet `INTERVAL` leaf in a file that does not record its Arrow schema is refused by column name before the column is planned. arrow-rs reads such a leaf as `Interval(DayTime)` without its months. See [durations and intervals](../reference/formats/tabular/parquet-arrow.md#durations-and-intervals) for the full rule.
- A column nested deeper than `MAX_NESTED_DEPTH` (32) is refused with `SchemaTooDeep`. `normalize_nested` visits every child of the column, including those after a leaf that falls back and those inside a dictionary, list-view or run-end-encoded child. A column deeper than the limit therefore never reaches the fallback, and the renderer's own depth ceiling never cuts a fallback column short.

### JSON and JSONL input

The JSON and JSONL readers treat depth differently, because a JSON value is already text. A column is read as `Utf8` holding each value's JSON text, with the source text of its numbers kept, in any of these cases:

- a value nests deeper than `MAX_INFERENCE_DEPTH` (32) levels
- one object has more than 4,096 distinct members (`MAX_JSON_SCHEMA_FIELDS`)
- a nested type meets a plain one

In these cases `infer_value_type` or `TypeAcc::absorb` returns `None` and the column's `Shape` becomes `Unrepresentable`. Nothing is refused and nothing is lost. The reader attaches the `typeNormalized` note through `column_changes_note`, as the Parquet and Arrow readers do for their fallback. When an object-wrapped `.json` file also takes the wrapper note, the one note carries both texts.

`serde_json`'s own recursion limit of 128 refuses a record nested deeper than about 126 levels before inference runs. Neither the reader nor the text rendering therefore recurses in proportion to the depth of an accepted value.

## One renderer for both paths

`write_json` and `write_elements` render a column one cell at a time, straight into a `Vec<u8>`. The writer-side flatten (`flatten_batch`) uses them for each nested column bound for a flat destination. The fallback uses them through `nested_to_json_cells`, which each reader's `normalize_batch` calls.

### Rules for every cell

Every cell follows the same rules, whichever path renders it:

- Field order is the struct's own field order. `serde_json` is configured with `preserve_order`, so the tree renderer described below also preserves insertion order, and writing fields in order reproduces it.
- A null member, list element or map value is written as `null`. A struct whose members are all null is `{"sku":null,"price":null}`, not `{}`.
- A cell that renders to the literal `null` becomes a null cell, not the text `null`.
- Signed and unsigned integer leaves from 8 through 64 bits render as JSON numbers. `UInt64` keeps its full range, including values above `i64::MAX`, because the Parquet and Arrow IPC readers keep `UInt64` leaves as `UInt64` instead of casting them to `Int64`.
- Finite floats render as JSON numbers. The others render as the strings `"NaN"`, `"inf"` and `"-inf"`, the same three spellings that `float_to_json` produces.
- `Float16` and `Float32` leaves print their value widened to `Float64`, as the readers widen them in columns that stay nested. A `Float32` 0.1 prints as `0.10000000149011612`.
- Binary leaves are `base64:` text, the tagged Base64 that every text output uses.
- Map keys go through the same renderer. A key that renders to a JSON string is used as that string, and any other key as its JSON text, so a `map<int32, decimal>` entry becomes `"2024":1.50`. Two keys of one map that render to the same text are a collision, because a JSON object cannot keep both entries. The conversion is refused as `map-key-collision`, naming the dotted column path, the key and the position of the repeated entry.
- A nested node at `MAX_NESTED_DEPTH` renders as `null`. This is a guard that no converted column reaches, on either path: the Parquet, Arrow IPC, ORC and Avro readers refuse a deeper column with `SchemaTooDeep`, and the JSON and JSONL readers [read it as text](#json-and-jsonl-input).

### Leaves only the fallback sees

The readers keep a column nested only when every leaf normalizes, and then cast each leaf to its normalized type. The renderer therefore meets the following leaf types only in the fallback, where the whole column keeps its original types.

`Date64`, `Null` and the timestamps in this table do normalize. They reach the fallback in their original type only when another leaf of the same column forces it. For a timestamp, the text then differs from that of a column that stays nested:

- With a time zone, a column that stays nested shows the UTC instant without an offset, such as `"2023-11-14T22:13:20"`. The fallback shows `"2023-11-15T03:43:20+05:30"` for the same instant in a +05:30 zone.
- In nanoseconds, a column that stays nested holds microseconds, with the digits below them cut. The fallback keeps the nanoseconds.

| Leaf | Text |
| --- | --- |
| `Decimal32`, `Decimal64`, `Decimal128`, `Decimal256` | arrow's display text, unquoted, at the declared scale: `1.50`, and `12300` for a scale of −2 |
| `Time32`, `Time64`, durations, intervals | arrow's display text as a string: `"01:01:01.005"`, `"2023-11-14T22:13:20.123"`, `"-PT1.5S"`, `"1 mons 2 days 3.000000000 secs"` |
| `Date64` | The calendar date of its instant, milliseconds divided by 86,400,000 and rounded down: `"2023-11-14"`, not a time of day. The text is the same with or without a fallback sibling. |
| Timestamp with a time zone, in any unit | An RFC 3339 string; see [Timestamps with a time zone](#timestamps-with-a-time-zone) |
| Dictionary-encoded | The value its key selects, and `null` when that value is null |
| List view | Its elements as a list |
| Run-end-encoded | The value of the run its row falls in |
| `Null` | `null` |

`Date32` and timestamps without a time zone have their own arms, which write the same text as arrow's display.

### Timestamps with a time zone

A timestamp with a time zone is written as an RFC 3339 string that identifies the stored instant exactly.

- When the zone's offset at that instant is a whole number of minutes, the text is the local time with arrow's `+HH:MM` offset: `"2023-11-15T03:43:20+05:30"`.
- When the offset has a seconds part, the instant is written in UTC with `Z`: `"1800-01-01T00:00:00Z"`. IANA zones used local mean time before about 1900, with offsets such as +05:53:28 for Asia/Kolkata and -04:56:02 for America/New_York. RFC 3339 cannot write such an offset, and cutting it to minutes would put the text up to 59 s from the stored instant.
- A value whose UTC year, or local year when the local text is used, is outside 0001 through 9999 is refused with `temporal-out-of-range` naming the column. It is never written as `+10000-01-01T…`. This is the text date range rule.
- A time zone that arrow cannot parse is refused with `value-out-of-range`.

The renderer's zone data ends in 2099. From 2100 on, a zone that observes daylight saving time repeats its last yearly rule, as in the ORC reader: `2100-07-01T12:00:00Z` in `Europe/Berlin` is `"2100-07-01T14:00:00+02:00"`. The offset is found as follows:

1. The instant is moved to the year from 2088 through 2099 in which the same calendar date falls on the same weekday. January 1 anchors an instant before February 29, and March 1 anchors an instant on February 29 or later.
2. The text takes the offset of the moved instant. It still names the stored instant.

The window starts after the last year with year-specific rules in the zone data, so every year in it follows the zone's yearly rule. Asia/Gaza and Asia/Hebron have per-year Ramadan rules through 2086, and Africa/Casablanca through 2087. A zone with one offset all year, a fixed offset and UTC keep that offset.

### Values the renderer refuses

The renderer refuses what it cannot write instead of writing a placeholder:

| Value | Refused with |
| --- | --- |
| A `Date32`, `Date64` or timestamp, with or without a time zone, outside the text date range | `temporal-out-of-range` and the dotted column path |
| A `Time32` or `Time64` value outside one day, such as a `Time32` past midnight | `temporal-out-of-range` and the dotted column path |
| Another value that arrow cannot display: a timestamp with a time zone that arrow cannot parse | `value-out-of-range` and the dotted column path |
| A type with no arm, which after the reader checks can only be a union | `unsupported-arrow-column` naming the column |

One case writes text instead of a refusal. When `inspect` samples a Parquet or Arrow IPC file, a value that the fallback would refuse with `temporal-out-of-range` becomes a cell that holds the raw value and the marker ` (out of range)`.

### Parity with the tree renderer

`array_value_to_json` is the `serde_json::Value` renderer that the JSON writer and column statistics use. It has none of the arms that only the fallback sees; those leaves fall through to `Value::Null`. It never meets them, because they occur only in columns that the readers turn into text first. Map keys are the exception: the tree renderer renders them through the direct renderer, so both render a key the same way.

For every arm that the two share, the direct renderer produces the same bytes as the tree renderer.

### Why the fallback does not use arrow-json

arrow-json's `LineDelimitedWriter`, with its defaults, is not used for the fallback because its output differs from the rules above:

- It drops null struct members and null map values.
- It writes binary as bare hex, and NaN and infinities as `null`.
- It fails the whole file on a map key that is not a string, and on a union.
- It writes its error message into the cell for a value that arrow cannot display.
- For a dictionary key whose value is null, it writes whatever the null value's slot holds.
- It allocates a working buffer for each `write` call, so rows have to be rendered in chunks, 64 at a time, with a chunk budget that quarters the chunk whenever it crosses the limit.

The two also print floats differently. arrow-json prints a `Float32` 0.1 as 0.1, without widening. For other floats the notation can differ but not the value: arrow-json writes `1.0e10`, `1.0e16` and `5.0e-324` where `serde_json` writes `10000000000.0`, `1e+16` and `5e-324`.

## What bounds the intermediate material

`MAX_NESTED_CELL_BYTES` is 16 MiB and bounds each cell. `write_json` stops at the first node it enters once the buffer is past the limit, and the finished cell is checked too. The row is refused with `Ours::NestedCellTooLarge` (`nested-cell-too-large`), naming the column and the limit. A conversion fails only when the file contains one cell that is itself over 16 MiB. Cells that add up to more than the limit still convert.

Each nested column has one `Vec<u8>` buffer, reused for every row. Neither path therefore holds more than one cell of rendered text beside each column it is building. The writer-side flatten builds all nested columns of a batch together, row by row, and ends its output batch after the row at which their text reaches 64 MiB. The remaining rows go into further batches.

## Decimal digits

The renderer writes arrow's display text for a decimal and never parses it back into a number, so the declared scale survives. A decimal map key keeps its digits the same way: the key is used as rendered text.

Reparsing the text through `serde_json::Number` would lose digits, because that type stores an `f64` when `serde_json` is built without `arbitrary_precision`, as it is here. For a `Decimal128(18,4)`, which arrow renders at its declared scale, the round trip rewrites:

| Rendered by arrow | After the round trip |
| --- | --- |
| `844.0090` | `844.009` |
| `9007199254740993.0000` | `9007199254740992.0` |
| `12345678901234567.8901` | `1.2345678901234568e+16` |

The last two are past 2^53. On the benchmark corpus the effect of such a reparse was total: a nested `Decimal128` column and a nested `Float64` column holding the same numbers converted to byte-identical CSV. The declared scale was not narrowed, it was erased.

## Objects with no fields in Parquet

Parquet is not a flat destination, but there is one nested shape it cannot hold: a struct with no fields. The `parquet` crate refuses the whole schema with `Parquet does not support writing empty structs`, which names no column. JSON input produces that shape whenever a column only ever holds `{}`, and Arrow IPC or Avro input can declare it directly.

`prepare_for` handles the shape before a Parquet write, so every reader is covered and the raw writer error does not reach users. `empty_structs_as_text` rewrites each struct with no fields as `Utf8` text `{}`:

- Null rows stay null.
- The rewrite reaches the struct at any depth inside structs, lists and map entries. Readers have already normalized `LargeList` and `FixedSizeList` to `List` by this stage, so `List` is the only list type to handle.
- Other structs, lists and maps keep their shape, with retyped children.
- One note names every rewritten column by its dotted path. Lists and map values add no path segment, the same convention as in a `map-key-collision` refusal.

The new schema comes from running the same rewrite over an empty array of each field's type, so the declared schema and the rewritten batches cannot drift apart. A schema with no empty struct passes through untouched, so only conversions that would otherwise fail pay for the rewrite.

JSON, JSONL and Arrow IPC output can hold an empty struct and are left alone.

## Implementation

The column plans are in `core/src/read/parquet/normalize.rs` and `core/src/read/arrow_ipc/normalize.rs`, and the Parquet list-view charge is in `core/src/read/parquet/views.rs`.

`core/src/nested.rs` holds the depth and cell-size limits and the nested-type test, and re-exports the surface other modules call. The rest is in `core/src/nested/`:

| Module | Holds |
| --- | --- |
| `prepare.rs` | per-output-format preparation and the empty-string tally |
| `empty_struct.rs` | the Parquet empty-struct rewrite and its note |
| `flatten.rs` | schema and batch flattening to JSON text |
| `json_text.rs` | the direct JSON text writer and the nested-to-text cells |
| `value.rs` | the `serde_json::Value` renderer |
| `temporal.rs` | date, timestamp and time-of-day rendering and range checks |
| `non_finite.rs` | the count and note of NaN or infinite floats written as text |
| `prefix.rs` | the bounded JSON text prefix of a nested cell, used by column statistics |

`nested_to_json_string` wraps `nested_to_json_cells` for tests and fuzzing only.

## Tests

| Test | What it pins |
| --- | --- |
| `leaves_only_the_fallback_sees_render_as_arrow_displays_them` | The text of each leaf type that only the fallback sees |
| `encoded_leaves_render_the_values_they_stand_for` | Null dictionary values, and list slices that start in the middle of a run |
| `map_keys_of_every_leaf_type_render_as_their_text` | Map keys |
| `a_leaf_the_renderer_cannot_write_is_refused_with_its_column` | The refusals of a time past midnight, a time zone arrow cannot parse, and a union |
| `direct_rendering_matches_the_json_value_renderer_arm_for_arm` | Parity of the two renderers over the fixture described below |
| `direct_rendering_stops_at_the_same_depth_ceiling` | The same parity past the depth ceiling |
| `narrow_numeric_struct_fields_keep_their_values_in_both_renderers` | Every narrower numeric arm and the nonfinite spellings |
| `narrow_numeric_list_elements_keep_values_and_nulls` | List leaves |
| `a_column_over_the_budget_still_renders_every_cell_that_fits` | Cells that add up to more than the cell limit still convert |
| `the_compatibility_fallback_keeps_decimal_digits_a_float_round_trip_would_lose` | Decimal digits in the fallback |

The parity fixture holds every shared arm except the narrower numeric ones: booleans, integers, floats including `0.1 + 0.2`, `1e300`, NaN and `-inf`, text with escapes and an emoji, binary, `Date32`, microsecond timestamps, a null, a nested struct, a list, a map with an escaped key and a map with integer keys.

`core/tests/parquet_empty_structs.rs` pins the top-level, nested, list, map, null, Arrow-sourced and Avro-sourced cases of the empty-struct rewrite. It also checks that a column with one non-empty object stays a struct and gets the missing-members note, not the empty-object one.
