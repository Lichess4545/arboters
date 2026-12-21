Read this when: you touch `/livez`, `/readyz`, `/metrics`, or what the health check reads.
It contains: what each probe and `/metrics` answers, and what it may depend on.

# Probes

- `/livez` always answers 200 while the HTTP server runs. It reads nothing. Never add dependencies to it.
- `/readyz` reads whether the health check finds Postgres ready: 503 until the first good check of our tables, and again whenever a check of them fails after its retries.
- `/metrics` answers what the metrics recorder holds, in Prometheus text format. It reads only the recorder, never a dependency: [metrics](metrics.md).
- The probes and `/metrics` have their own listener, apart from the public account pages.

What happens when something stops: [crash-only](../actors/crash-only.md).
