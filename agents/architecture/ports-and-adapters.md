Read this when: a domain needs something from outside the process: a database, an external service, or chat.
It contains: what a port is, and what an adapter may do.

# Ports and adapters

- A domain defines a port as a trait, in the domain's own module, with only the methods the domain calls.
- An adapter connects the domain to one outside thing: Postgres, heltour, Lichess, Zulip, or a browser. Most implement a port. The account `Pages` and the Zulip `Inbox` instead take requests from outside and call the domain.
- An adapter never calls another port. A Postgres implementation never calls heltour inside its transaction; it does its own work and answers. Ordering work across ports is [orchestration](orchestration.md).
- One adapter type may implement several ports, each in its own file: `Heltour` implements `scheduling::Rounds` in `heltour/rounds.rs`.
- An adapter decides no domain rule: [one place per rule](one-place-per-rule.md).
- A domain never takes an adapter's client. It defines the port it needs, and the client implements it, so the domain changes only when what it needs changes. Some domains still take a client: [known deviations](known-deviations.md).

Database ports: [data access](data-access.md). Requests to services: [external calls](external-calls.md).

Enforced by `tests/architecture/main.rs`.
