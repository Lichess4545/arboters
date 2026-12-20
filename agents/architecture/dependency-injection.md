Read this when: you add a constructor, a new actor, or change how `app` builds things.
It contains: how dependencies are passed in, and why only `app` picks adapters.

# Dependency injection

- A type takes what it uses in its constructor: its ports, as generic parameters bounded by the port trait (`Linker<A: Accounts, P: Players, C: ChatAccounts, M: Messenger>`), and any service client it calls directly ([ports and adapters](ports-and-adapters.md)).
- `app` is the only place that picks concrete adapters and wires them together. Everything else receives its adapters and clients, so tests can build it with the real ones against a test database or a fake server.
- No globals, statics holding state, or service locators.
- Pass what is used, not a big bag. Give a type the port, the value, or the closure it needs: `OpenLeagues` is a closure `app` builds from heltour's `ActiveLeagues`, so `accounts` gets the open leagues without depending on the heltour sync.

Actor wiring: [actor messages](../actors/messages.md). Settings: [configuration](../operations/configuration.md).
