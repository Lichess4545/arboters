Read this when: you name a module, type, trait, function, or file.
It contains: plain names and the banned jargon.

# Names

- Name things for what they do in this system (`Subscriptions`, `GameMonitor`, `Notifier`), not for the pattern or layer behind them.
- Do not add words like `Repository`, `Manager`, `Service`, `Handler`, `Helper`, `Impl`, `Wrapper`, `Factory`, or `Wire` for no reason.
- A technical word belongs in a name only when it is the most direct description of the thing, as with `postgres`, `http`, or `json`.
- A banned word that is the most direct description is allowed by listing the name, its file, and the reason in `DIRECT_DESCRIPTIONS` in `tests/architecture/main.rs`, as with `SERVICE_NAME`, OpenTelemetry's `service.name`.
- Name a module for what it does for the domain, not for the endpoint it calls: no `export` or `poll`.

Enforced by `tests/architecture/main.rs`.
