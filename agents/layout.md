Read this when: you need to find which module owns something.
It contains: one line per module with what it owns.

# Layout

| Path | Owns |
| --- | --- |
| `src/chat/` | Chat concepts: users, conversations, messages, joins, sending messages, and reading small typos |
| `src/lichess/` | Lichess's concepts: its games, players, and settings, with no requests |
| `src/lichess_api/` | The Lichess adapter: every request to Lichess, including the OAuth sign-in |
| `src/commands/` | Handing each chat command to the domains that answer it, and keeping a reply's proposals until its sender confirms them |
| `src/game_monitor/` | Fixtures in, game events out: finding a league's pairings among Lichess games, live and on recheck |
| `src/health/` | Checking Postgres, heltour, Lichess, and Zulip, and publishing what it finds |
| `src/heltour/` | The heltour adapter: heltour's league concepts, every request to heltour, and the sync that turns its leagues into fixtures |
| `src/subscriptions/` | Who wants to be told what, and telling them |
| `src/responses/` | Answers to chat phrases |
| `src/accounts/` | Which Lichess account a chat user plays each league with, linking it, and the account pages |
| `src/league_channels/` | Which leagues a channel or topic is registered with, and for what |
| `src/scheduling/` | When games are played: reading dates and times, and scheduling a pairing's game |
| `src/league_games/` | Which games count for a league: reporting them, warning about and announcing them, and taking game links posted in a league's channels |
| `src/status/` | Posting startup, connection, health, and shutdown messages to the status channel |
| `src/zulip/` | The Zulip adapter: every request to Zulip, sending messages, and the inbox that reads every event |
| `src/app/` | Configuration, the database pool, telemetry, the HTTP server, and the wiring of every adapter and actor |
| `src/telemetry.rs` | What every module logs with |
| `src/http_client.rs` | Building the HTTP clients every request goes through, which carry our User-Agent |
| `src/testing.rs` | What the tests share |
| `migrations/` | `sqlx` migrations |
| `grafana/arboters.json` | A Grafana dashboard over the JSON log lines in Loki |
| `flake.nix` | The release build and the container images |
| `ci/` | Release hooks, the nixpkgs pin check, and the pull request check |

Which modules each one may import is the `DEPENDENCIES` table in `tests/architecture/main.rs`, which enforces it.

