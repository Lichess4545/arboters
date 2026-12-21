Read this when: you add an actor, or add work to an existing one.
It contains: one responsibility per actor, and what an actor owns.

# Responsibility

- Actors use `kameo`.
- Each actor has a single responsibility and owns all of it: its state, its subscriptions, its decisions, and its outputs. It is self-contained, not half-done by its callers.
- An actor subscribes itself. It asks for what it follows when it starts; `app` only hands it the `Recipient` to ask.
- An actor delivers its own output. Nobody else finishes the job for it.
- When a second responsibility appears, make a second actor rather than widening the first.

How actors reach each other: [messages](messages.md).
