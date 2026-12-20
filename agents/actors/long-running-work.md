Read this when: you need a loop, a timer, a poll, or a stream that runs for the life of the process.
It contains: why long-running work is an actor, and how a task may be owned.

# Long-running work

- Long-running work is an actor, not a detached `tokio::spawn` task, so it is started, watched, and stopped like every other part of the process.
- When an actor needs a task for a stream or a socket, it owns the task's `JoinHandle` and ends the task when it stops: `game_monitor/live.rs` aborts its stream task on drop, and the `Inbox` keeps its reading task.
- Never spawn a task without keeping its handle.

The code breaks this rule in places: [known deviations](../architecture/known-deviations.md). Why a stop matters: [crash-only](crash-only.md).
