Read this when: you decode a payload from Lichess, heltour, Zulip, the database, or a form.
It contains: decoding into domain types, and where errors are logged.

# Boundaries

- Decode external data at the adapter, into `serde` types built from domain newtypes and enums ([types](../style/types.md)).
- Shape the types so impossible combinations cannot exist. A payload that does not fit is a decode error, logged right there in the adapter.
- Domain types never model garbage. There is no "what if Lichess sends nonsense" branch in the domain. For example, a game's result cannot be a checkmate with no winner.
- When a domain type allows a combination the outside service cannot send, move the check into the adapter's decode.
- Log the error with structured fields: [telemetry](../operations/telemetry.md).

What to test about decoding: [what to test](../testing/what-to-test.md).
