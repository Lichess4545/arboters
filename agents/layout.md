Read this when: you need to find which module owns something, or who sends what to whom.
It contains: one line per module with what it depends on, and the flow of messages and channels.

# Layout

| Path | Owns | Depends on |
| --- | --- | --- |
| `src/chat/` | Chat concepts independent of Zulip: users, conversations, incoming, overheard and outgoing messages, joins, the `Messenger` port, and `spelling` | nothing |
| `src/lichess/` | Lichess data types, `lichess::Config`, and `lichess::Api`, every request to Lichess, including the OAuth sign-in | nothing |
| `src/commands/` | The `Commands` actor and `Listener`, which send each command to the domains that parse it, and the proposals of its replies, kept through `Confirmations` and `PostgresConfirmations` until their sender confirms them | `chat` |
| `src/game_monitor/` | Fixtures in, game events out: `League`, `Fixtures`, the `GameMonitor` actor, its stores, the `Rechecker` actor, which asks Lichess for each fixture's games since its last answer, one request at a time and paced, and the shared HTTP clients | `lichess`, `health` |
| `src/health/` | The `HealthCheck` actor, which checks Postgres, heltour, Lichess, and Zulip and publishes `Health` | `heltour`, `lichess`, `zulip` |
| `src/heltour/` | Heltour's league concepts, `ActiveLeagues`, the `Heltour` client, which retries a game's link or result update after a failure that may pass, its implementations of `Rounds`, `Players`, and `ChatAccounts`, and the heltour sync | `chat`, `game_monitor`, `lichess`, and the ports it implements in `accounts` and `scheduling` |
| `src/subscriptions/` | Who wants to be told what: `Subscriptions` and its Postgres implementation, the `Notifier`, and `SubscriptionCommands` | `chat`, `commands`, `game_monitor`, `heltour`, `league_games`, `lichess`, `scheduling` |
| `src/responses/` | Answers to chat phrases: `Responses` and its Postgres implementation, the `MessageReader` port, the `Responder`, and `ResponseCommands` | `chat`, `commands` |
| `src/accounts/` | Which Lichess account a chat user plays each league with: `Links`, `Accounts` and `PostgresAccounts`, which also implements `PlayersOf`, the `ChatAccounts` and `Players` ports, `Linking`, `PageLinks`, the account `Pages`, the `Linker`, `LinkCommands`, and `RuleCommands` | `chat`, `commands`, `game_monitor`, `lichess`, the port it implements in `scheduling`, and `heltour` in `rule_commands` only |
| `src/league_channels/` | Which leagues a channel or topic is registered with, for which `Intent`: `LeagueChannels` and its Postgres implementation, and `LeagueChannelCommands` | `chat`, `commands`, `game_monitor`, `heltour` |
| `src/scheduling/` | When games are played: the `Scheduler`, the `Rounds` and `PlayersOf` ports, and reading dates and times | `chat`, `commands`, `game_monitor`, `heltour`, `league_channels`, `lichess` |
| `src/league_games/` | Which games count for a league: the `Reporter`, which reports valid games to heltour when `ARBOTERS_LEAGUE_GAMES__REPORT=true` and publishes, as a `GameReport` named for its league, a warning when a game starts against the league's settings and each league's outcome when it finishes, deciding which games against the settings are worth telling, and `GameLinks`, which hands the game of a Lichess link posted in a channel registered for a league's games to the `GameMonitor`, and tells the `Reporter` it was asked about | `chat`, `game_monitor`, `heltour`, `league_channels`, `lichess` |
| `src/status/` | The `Status` actor, which posts startup, connection, health, and shutdown messages to `ARBOTERS_STATUS__CHANNEL` | `chat`, `game_monitor`, `health` |
| `src/zulip/` | The Zulip adapter: `zulip::Api`, `ZulipMessenger`, `ZulipMessageReader`, and the `Inbox` actor, which turns a thumbs-up into a confirmation | `chat`, `responses` |
| `src/app/` | Config, database pool, telemetry, the HTTP server with the probes and account pages, and the wiring of every adapter and actor | everything |
| `src/telemetry.rs` | What every module logs with: `cause_of`, an error's source chain, `listed`, and `actor_name`, an actor's name without its path or type parameters | nothing |
| `src/testing.rs` | What the tests share | |
| `migrations/` | `sqlx` migrations | |
| `grafana/arboters.json` | A Grafana dashboard that counts the JSON log lines in Loki | |
| `flake.nix` | The release build and the container images | |
| `ci/` | Release hooks, the nixpkgs pin check, and the pull request check | |

Enforced by `tests/architecture/main.rs`.

## Who sends what

- The heltour sync publishes `ActiveLeagues` on a `watch` channel to `SubscriptionCommands`, `LeagueChannelCommands`, `RuleCommands`, the `Scheduler`, and the `OpenLeagues` that `app` builds for linking. It sends each league's fixtures to the `GameMonitor` as `SubmitFixtures`.
- The `GameMonitor` publishes each `GameEvent` on a `broadcast` channel to the `Notifier` and the `Reporter`, its active fixtures on a `watch` channel to the `Rechecker`, and `StreamConnected` to `Status`.
- The `Reporter` publishes each `GameReport` on a `broadcast` channel to the `Notifier`, which tells a warning to the league's subscribers to started games and an outcome to its subscribers to finished games.
- The `Rechecker` sends the ended games it finds to the `GameMonitor`, as the Lichess stream does, and so does `GameLinks` with each linked game it reads from Lichess.
- `HealthCheck` publishes `Health` on a `watch` channel to `/readyz`, the `GameMonitor`, and `Status`.
- The `Inbox` hands each command to `Commands` and posts its answer, each other channel message to the actors that sent it `Overhear` (the `Responder`, the `Scheduler`, and `GameLinks`), and each user who joins to the actors that sent it `WatchJoins` (the `Linker`).
- After posting or editing a reply, the `Inbox` sends it to `Commands` as `Replied`, with what it proposes. It sends each thumbs-up added to a message to `Commands` as `Confirm`, and edits the message with the answer.
- The `Scheduler` sends each game it schedules to the `Notifier` as `GameScheduled`.
