Read this when: one actor needs to send to, ask, or follow another.
It contains: `Recipient<M>`, channels for fan-out, and where concrete actor types may appear.

# Messages

- Actors talk to each other through `Recipient<M>` (or `ReplyRecipient<M, R>` when they need an answer), never through a concrete `ActorRef<SomeActor>`. The `GameMonitor` gets the status actor as a `Recipient<StreamConnected>`.
- Concrete `ActorRef` types appear only in `app`, which spawns and stops the actors, and for an actor's reference to itself.
- One publisher with many followers uses a channel the publisher owns: `broadcast` for events every follower must see, `watch` for the latest value. The `GameMonitor` publishes game events on a `broadcast` channel.

Enforced by `tests/architecture/main.rs`.
