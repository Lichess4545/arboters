Read this when: you test an adapter for Lichess, heltour, or Zulip, or code that calls one.
It contains: the local fake server, and what an adapter test covers.

# External services

- Test adapters for external services we cannot run locally (Lichess, heltour, Zulip) against a local HTTP server that speaks their protocol, with `wiremock`.
- An adapter test covers only what our code sends and what it does with the answer.

What not to test: [what to test](what-to-test.md).
