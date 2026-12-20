Read this when: you add a test file or a doc test.
It contains: where tests go and how they are declared.

# Where tests live

- Tests live beside the code, not inside it.
- Public API gets doc tests.
- Every other test goes in `foo/tests.rs`, declared in `foo.rs` with `#[cfg(test)] mod tests;`.
- Never write an inline `mod tests { ... }` block.
- What the tests share (Lichess users, league tags, fixtures, the `Collector` actor) lives in `src/testing.rs`.

Enforced by `tests/architecture/main.rs`.
