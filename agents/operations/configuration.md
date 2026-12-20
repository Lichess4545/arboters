Read this when: you add or change a setting.
It contains: environment variables, their names, and where settings types live.

# Configuration

- All configuration comes from environment variables.
- Application settings live under `ARBOTERS_`, with `__` separating nesting levels: `ARBOTERS_DATABASE__URL`.
- OpenTelemetry uses the standard `OTEL_*` variables.
- A setting's type is its component's `Config`, in that component's `config.rs`: [files](../style/files.md).
- No setting may carry a particular league's facts: [no built-in league](../leagues/no-built-in-league.md).

Secret settings: [secrets](secrets.md).
