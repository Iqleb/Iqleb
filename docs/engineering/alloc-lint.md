# Raw allocation allowlist

`cargo xtask alloc-lint` finds every allocation in `core/src` and `iqleb-image/src` whose size is not a literal, a `const`, a bounded `min` or a `charged_*` helper call, and fails when one has no entry in the allowlist. This page explains the allowlist, its baseline count, how entries follow moved code, and which allocation methods `clippy.toml` bans. The full rules are in [the alloc-lint check](../ci.md#the-alloc-lint-check).

The allowlist is `.agents/policy/alloc-lint-allowlist.txt`. Its entry count is the burn-down metric, and it only shrinks. `cargo xtask alloc-lint --summary` prints the current count.

## Baseline

The burn-down starts from 293 entries: 233 in `core/src` and 60 in `iqleb-image/src`.

| Family | `core/src` | `iqleb-image/src` |
| --- | --- | --- |
| `with_capacity` | 85 | 6 |
| `vec![x; n]` | 61 | 14 |
| `resize` / `resize_with` | 24 | 6 |
| `read_exact` | 19 | 20 |
| `read_to_end` / `read_to_string` | 13 | 4 |
| `repeat` | 12 | 0 |
| `reserve` family | 3 | 6 |
| range collect (`collect`, `unzip`, `from_iter`, `extend`) | 16 | 4 |
| `zeroed` / `new_uninit_slice` | 0 | 0 |

The baseline entries were not reviewed one by one. Migrating a reader to the `charged_*` helpers deletes its entries.

## What the count means

The scanner counts syntax, not data flow.

- It includes sites whose size is not read from the file, such as `Vec::with_capacity(columns.len())`, and sites that a nearby `if` bounds.
- It excludes calls inside third-party crates, sizes that are literals or constants, and all test code.

## Moving code

An entry is keyed by `path:snippet`, so moving an allocation line to another file leaves one stale entry and one new site. `cargo xtask alloc-lint --rewrite-moves` pairs an unmatched entry with an unmatched site only when all of these are true:

- The snippet is the same and the paths differ.
- The site is the only unmatched site with that snippet at another path.
- The entry is the only unmatched entry with that snippet.

Two entries or two sites with one snippet cannot be paired by snippet, so they stay for a hand edit.

The rewrite changes only the path before the first `:`. Line endings, reasons, order and the entry count are kept, and a second run finds nothing to do.

## Methods banned by clippy

`clippy.toml` bans a method through `clippy::disallowed_methods` only when the whole workspace has no call to it, tests included. The reason is that `cargo clippy --workspace --all-targets --locked -- -D warnings` lints test targets too.

| Method | Non-test sites | Test sites | Status |
| --- | --- | --- | --- |
| `Vec::with_capacity` | 224 | 38 | not banned |
| `String::with_capacity` | 44 | 6 | not banned |
| `Vec::reserve_exact` | 6 | 0 | not banned |
| `Vec::try_reserve_exact` | 8 | 0 | not banned |
| `Vec::resize` / `resize_with` | 123 | 209 | not banned |
| `Read::read_exact` / `read_to_end` / `read_to_string` | 472 | 113 | not banned |
| `HashSet::with_capacity` | 4 | 0 | not banned |
| `Vec::into_boxed_slice` | 2 | 3 | not banned |
| `Vec::extend_from_within` | 0 | 1 | not banned (a test calls it) |
| `Vec::reserve`, `Vec::try_reserve` | 0 | 0 | banned |
| `String::reserve`, `reserve_exact`, `try_reserve`, `try_reserve_exact` | 0 | 0 | banned |
| `HashMap::with_capacity`, `VecDeque::with_capacity` | 0 | 0 | banned |

The sites were counted on 2026-11-05 on Linux with default features, by running a temporary `disallowed-methods` list through `cargo clippy --workspace --all-targets --locked`. The counts are clippy diagnostics. A file built by several targets is counted once per target, so the numbers are an upper bound.

- Methods with live production sites, such as `Vec::reserve_exact` and `String::with_capacity`, stay under `alloc-lint` and its allowlist.
- The banned methods have no site, so the ban only stops a new unbounded reservation from appearing. A caller that needs one uses a `charged_*` helper.
- `Vec::shrink_to_fit`, `set_len` and `from_raw_parts` also had no site, but they are not entry points for an allocation size, so they are left out.

### Adding a ban

When the last site of a method that is not banned is migrated to the charge helpers, add the method to `clippy.toml` in the same change. The condition is that its entries have left the allowlist and that no test calls it.

The ban list runs on the default Linux feature set. A method used only behind another feature or `cfg(windows)` is checked by the `clippy-features` and Windows-target clippy runs in `cargo xtask preflight`.

The `clippy.toml` paths use the `alloc::`/`std::` names that the clippy of `rust-version = "1.90.0"` resolves. An unresolved path is a warning, which `-D warnings` turns into a failure.
