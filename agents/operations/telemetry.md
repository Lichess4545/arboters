Read this when: you log or trace.
It contains: `tracing`, OTLP export, the JSON log shape, errors, and actor spans.

# Telemetry

- Telemetry uses `tracing`.
- It is exported through OpenTelemetry (OTLP) when `OTEL_EXPORTER_OTLP_ENDPOINT` is set.
- Without it, logs are JSON lines on stdout, one object per event: `timestamp`, `level`, `message`, the event's fields at the top level, `target`, and `span`, the innermost span. `ARBOTERS_TELEMETRY__LOG_FORMAT=pretty` prints them for people instead.
- Log as structured fields, not interpolated strings, named from [log fields](log-fields.md), at the level [log levels](log-levels.md) gives: `tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = chat_user.0, "could not ...")`.
- A message is a fixed string that names the event. Dashboards count events by their message, so rename one only together with the dashboard in `grafana/`.
- Log an error as `error = %error, error.cause = telemetry::cause_of(&error)`. `cause_of` writes the error's sources, joined by `: `, and leaves the field out when there are none. Never log an error with `?`: its `Debug` is not for people, and an `Option` shows as `Some(...)`.
- Log a duration as a number of seconds, `retry_in_seconds = delay.as_secs_f64()`, never as `?delay`.
- Log several values of one kind, such as a game's leagues, with `telemetry::listed`.
- Every actor names itself with `fn name() -> &'static str { actor_name::<Self>() }` in its `impl Actor`, so kameo's `actor.handle_message` span shows the actor's name, not its full generic type.

Metrics: [metrics](metrics.md).
