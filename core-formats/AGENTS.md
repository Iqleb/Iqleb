# Format matrix rules

These rules extend the root `AGENTS.md` for `core-formats/**`.

- `iqleb-formats` owns the format enums and conversion matrix shared by Rust
  and the frontend.
- After a matrix or other functional change, run `cargo test -p iqleb-formats`
  and `cargo xtask gen-frontend-formats --check` before reporting success.
- The crate forbids unsafe code.
