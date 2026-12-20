Read this when: you log, trace, or record a metric.
It contains: `tracing`, OTLP export, and structured fields.

# Telemetry

- Telemetry uses `tracing`.
- It is exported through OpenTelemetry (OTLP) when `OTEL_EXPORTER_OTLP_ENDPOINT` is set.
- Log as structured fields, not interpolated strings: `tracing::warn!(error = %error, user = chat_user.0, "could not ...")`.
