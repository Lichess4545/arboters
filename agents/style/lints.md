Read this when: clippy or rustc warns, or you want to suppress a lint.
It contains: the lint levels, the guide rules clippy enforces, and how to suppress one.

# Lints

- Clippy runs with `pedantic`, `nursery`, and restriction lints, all with `-D warnings`. The restriction lints forbid `unwrap`, `expect`, `panic`, printing to stdout or stderr, and indexing outside tests. The levels are in `[lints]` in `Cargo.toml` and in `clippy.toml`.
- `clippy.toml`'s `disallowed-methods` and `disallowed-macros` enforce rules from these guides, each naming its guide in its `reason`:
  - `tokio::spawn`, `tokio::task::spawn`, and `std::thread::spawn`: [long-running work](../actors/long-running-work.md).
  - `reqwest::get`, `reqwest::Client::new`, `reqwest::Client::builder`, and `reqwest::ClientBuilder::new`: [external calls](../architecture/external-calls.md). Build clients with `game_monitor::http_client()`, in tests too.
  - `std::env::var`, `std::env::var_os`, `std::env::vars`, and `std::env::vars_os`: [configuration](../operations/configuration.md).
  - `std::thread_local!` and `tokio::task_local!`: no statics holding state, [dependency injection](../architecture/dependency-injection.md).
- These lints fire in tests too; clippy has no setting that allows them there.
- Never silence a lint broadly.
- If a lint must be suppressed, use a narrowly scoped `#[expect(...)]` on the one item or statement that needs it, with a `reason` that names the guide or [known deviation](../architecture/known-deviations.md) that allows it. The sanctioned uses are `game_monitor::http_client_builder`, an actor's own stream or socket task, a test's fake server, OpenTelemetry's check for `OTEL_EXPORTER_OTLP_ENDPOINT`, and the known deviations.
