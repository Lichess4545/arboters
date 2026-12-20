Read this when: clippy or rustc warns, or you want to suppress a lint.
It contains: the lint levels and how to suppress one.

# Lints

- Clippy runs with `pedantic`, `nursery`, and restriction lints, all with `-D warnings`. The restriction lints forbid `unwrap`, `expect`, `panic`, and indexing outside tests. The levels are in `[lints]` in `Cargo.toml` and in `clippy.toml`.
- Never silence a lint broadly.
- If a lint must be suppressed, use a narrowly scoped `#[expect(...)]` on the one item that needs it.
