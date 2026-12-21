Read this when: you add or change a request to Lichess, heltour, or Zulip.
It contains: where requests and their wire types live, and the HTTP clients.

# External calls

- Every request to an outside service, and the `serde` types for its answers, lives in that service's adapter, laid out by the service's paths:
  - Lichess: `lichess::Api`, in `src/lichess/api.rs` and `src/lichess/api/`;
  - heltour: `heltour::Heltour`, in `src/heltour/api.rs`;
  - Zulip: `zulip::Api` and the other Zulip adapters in `src/zulip/`.
- Domains never build a request or decode a service's JSON. They reach a service through a port they define, and get back domain types: [ports and adapters](ports-and-adapters.md). Domains that still take a client are [known deviations](known-deviations.md).
- Every request to Lichess and heltour goes through a client from `game_monitor::http_client()`, so it carries our User-Agent, `arboters/<version> (+https://github.com/Lichess4545/arboters)`. The Lichess OAuth token exchange uses `game_monitor::http_client_without_redirects()`, because it must not follow redirects.
- `app` builds one `lichess::Api` that everything asking Lichess shares.

Before relying on how a service behaves: [evidence](../contributing/evidence.md).
