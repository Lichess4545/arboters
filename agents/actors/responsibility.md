Read this when: you add an actor, or add work to an existing one.
It contains: one responsibility per actor, and what an actor owns.

# Responsibility

- Actors use `kameo`.
- Each actor has a single responsibility and owns all of it: its state, its subscriptions, its decisions, and its outputs. It is self-contained, not half-done by its callers.
- An actor subscribes itself. The `Linker` sends `WatchJoins` and the `Scheduler`, `Responder`, and `GameLinks` send `Overhear` to the inbox when they start; `app` only hands them the inbox's `Recipient`.
- An actor delivers its own output. The `Notifier` renders each event and sends it through `Messenger`; nobody else finishes the job for it.
- When a second responsibility appears, make a second actor rather than widening the first.

How actors reach each other: [messages](messages.md).
