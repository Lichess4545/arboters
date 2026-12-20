Read this when: you add or change a request to Lichess, heltour, or Zulip.
It contains: where requests and their wire types live, and the HTTP clients.

# External calls

- Every Lichess request, and the `serde` types for its answer, lives in `lichess::Api` (`src/lichess/api.rs` and `src/lichess/api/`), laid out by Lichess's paths.
- Every heltour request lives in `heltour::Heltour`, in `src/heltour/api.rs`. Every Zulip request lives in `zulip::Api` and the other Zulip adapters in `src/zulip/`.
- Domain modules never build a request or decode a service's JSON. They call an API method and get back domain or `lichess` types. Older code that did otherwise is not precedent.
- Every request to Lichess and heltour goes through a client from `game_monitor::http_client()`, so it carries our User-Agent, `arboters/<version> (+https://github.com/Lichess4545/arboters)`. The Lichess OAuth token exchange uses `game_monitor::http_client_without_redirects()`, because it must not follow redirects.
- `app` builds one `lichess::Api` that everything asking Lichess shares.

Before relying on how a service behaves: [evidence](../contributing/evidence.md).
