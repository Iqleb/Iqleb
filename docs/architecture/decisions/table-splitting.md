# Splitting one table into parts

This record states which ways of splitting one table into several sheets or workbooks are in scope, and where partitioning ends and filtering begins. The option rules, sheet names, limits and refusals are in [Splitting a table for Excel](../../reference/formats/tabular/table-splitting.md).

- Status: Accepted
- Date: 2026-12-22

## Context

An Excel sheet holds 1,048,576 rows, so a longer table cannot be written to one sheet. Without a split it is refused with `excel-row-limit`. There are two ways to write such a table:

- continue on another sheet or workbook after a number of rows;
- write one sheet or workbook per distinct value of a column.

Transformations, column selection included, are out of scope under the [product boundaries](../product-boundaries.md), so the boundaries have to say whether a split is one.

## Decision

Both splits are in scope as partitioning, for the sheets of one workbook and for separate workbooks. Any other target needs its own decision. This record sets no tier for the feature, and it adds no dependency.

A split keeps to these rules:

- Every source row is written exactly once, unchanged, in source order within its part.
- Every column is kept, including the column a split uses.
- The user names a column, never a value, a condition or an expression.
- Nothing is sorted, filtered, deduplicated, aggregated or renamed.

The difference from filtering is exact: a filter drops rows and a partition never does. The row counts of the parts therefore add up to the row count of the source, which `--verify` can check.

Splitting into the sheets of one workbook is built. Splitting into separate workbooks is in scope but not built.

## Product boundary check

The decision touches the rule against editing data and running transformations, and [`product-boundaries.md`](../product-boundaries.md) names both splits as in scope. Both stay offline, on local files and inside the Tabular family. They change which sheet or file a row is written to, never the row.

## Alternatives

| Alternative | Why it was not chosen |
|---|---|
| Allow only the split by row count | Users would have to divide a table by branch or month by hand |
| Allow neither split | Every table above the sheet limit would stay refused |

## Consequences

- The [reference page](../../reference/formats/tabular/table-splitting.md) is the specification for sheet names, order, ceilings and refusals. The writer, the command line, verification and the desktop app follow it. A split that is not built yet needs these points fixed on that page before any code is written.
- A proposal that selects, drops, orders or combines rows stays out of scope, also when it is offered as an option of a split.

## Recheck trigger

None: the decision rests on no external dependency.
