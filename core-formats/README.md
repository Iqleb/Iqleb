# iqleb-formats

The format matrix of [Iqleb](https://github.com/Iqleb/Iqleb): the input
and output formats it knows, their families and file extensions, and which
conversions exist. It has no dependency unless the `serde` or `ts-export`
feature is on.

> This crate is a preview. It is a separate crate that `iqleb-core` depends on.
> Nothing in it is stable before 1.0, and its public surface was not reviewed
> for outside callers. Use the re-exports of `iqleb-core` (`InputFormat`,
> `OutputFormat`, `Family`, `allowed_outputs`, `routes`) instead of depending
> on it directly, and pin the exact version if you do.

MIT licensed.
