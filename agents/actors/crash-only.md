Read this when: you handle an actor or task that stops, or add one to `app`.
It contains: the crash-only rule and how `app` enforces it.

# Crash-only

- Arboters is crash-only. If an actor, the heltour sync, or the finished games recheck stops, the process exits with an error and Kubernetes restarts it.
- Every actor and task `app` starts joins the `tokio::select!` in `app::run`, which turns an unexpected stop into the process's error. Add each new one there, with its own "stopped unexpectedly" message.
- A health check that cannot pass stops the process with its cause, which the status channel shows.

Probes: [probes](../operations/probes.md).
