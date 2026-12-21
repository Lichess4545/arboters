Read this when: you commit, or hand work back.
It contains: the checks every commit must pass.

# Gates

Run them inside `devenv shell`, or all at once with `devenv test`. Each must be clean:

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo nextest run`
- `cargo test --doc`
