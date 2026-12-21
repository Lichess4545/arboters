Read this when: you record a metric, or add one.
It contains: where a metric is declared and recorded, how it is named and labelled, and where `/metrics` is served.

# Metrics

- Code records metrics through the `metrics` crate. Only `app` knows the Prometheus exporter: it installs the recorder before anything starts, and serves it at `/metrics` on the probes listener ([probes](probes.md)).
- The recorder is the one process-wide state, and only `app` installs it.
- A module's metrics live in its own `metrics.rs`: a named constant for each metric's name, a `describe()` that gives each its help text and unit, and small functions named for what happened, which record it. A call site records with one call. For example, `metrics::game_event_published(&event)`.
- `app` calls every module's `describe()` once the recorder is installed. Add the new module's call when you add its `metrics.rs`.
- A request to an outside service is measured where its adapter sends it, through `telemetry::metrics::measured`, with the adapter's method as the endpoint ([external calls](../architecture/external-calls.md)).
- A value read on a timer, such as the runtime, the process, or the database pool, is sampled by the actor `app` runs for that. Never start a task to sample.

## Names

- Our metrics are named `arboters_<what>` in snake case.
- A counter ends in `_total`. A duration is a histogram in seconds, ending in `_seconds`. A size is in bytes, ending in `_bytes`. A gauge has no suffix.
- When events take time, record one duration histogram with the outcome as a label. Its `_count` counts the events, so it needs no counter beside it.

## Labels

- Every label value comes from a bounded set: an enum mapped in the module's `metrics.rs`, a route template, an HTTP status, a service, or a league's source and key.
- Never a chat user, Lichess account, game, message, raw path, URL, or error text.
- A label value is lower snake case, except a value shared with the logs, such as a service, which is written as the logs write it ([log fields](log-fields.md)).
- A league label is the league's `league_source` and `league_key`, as its source gives them ([no built-in league](../leagues/no-built-in-league.md)).
