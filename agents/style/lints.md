Read this when: clippy or rustc warns, or you want to suppress a lint.
It contains: the lint levels, the guide rules clippy enforces, and how to suppress one.

# Lints

- Clippy runs with `pedantic`, `nursery`, and restriction lints, all with `-D warnings`. The restriction lints forbid `unwrap`, `expect`, `panic`, printing to stdout or stderr, and indexing outside tests. The levels are in `[lints]` in `Cargo.toml` and in `clippy.toml`.
- `clippy.toml`'s `disallowed-methods` and `disallowed-macros` enforce rules from these guides. Each entry's `reason` names its guide and what to use instead.
- These lints fire in tests too; clippy has no setting that allows them there.
- Never silence a lint broadly.
- If a lint must be suppressed, use a narrowly scoped `#[expect(...)]` on the one item or statement that needs it, with a `reason` that names the guide or [known deviation](../architecture/known-deviations.md) that allows it.
