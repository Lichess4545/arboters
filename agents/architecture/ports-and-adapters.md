Read this when: a domain needs something from outside the process: a database, an external service, or chat.
It contains: what a port is, what an adapter may do, and the ports that exist.

# Ports and adapters

- A domain defines a port as a trait, in the domain's own module, with only the methods the domain calls.
- An adapter connects the domain to one outside thing: Postgres, heltour, Lichess, Zulip, or a browser. Most implement a port. The account `Pages` and the Zulip `Inbox` instead take requests from outside and call the domain.
- An adapter never calls another port. A Postgres implementation never calls heltour inside its transaction; it does its own work and answers. Ordering work across ports is [orchestration](orchestration.md).
- One adapter type may implement several ports, each in its own file: `Heltour` implements `scheduling::Rounds` in `heltour/rounds.rs`, `accounts::Players` in `heltour/players.rs`, and `accounts::ChatAccounts` in `heltour/chat_accounts.rs`. `PostgresAccounts` implements `scheduling::PlayersOf` in `accounts/players_of.rs`, on top of `Accounts` and the decision in `Links`.
- An adapter decides no domain rule: [one place per rule](one-place-per-rule.md).
- Some domains call a service's client directly, without a port: the `GameMonitor`, the `Rechecker`, `GameLinks`, and the account pages take `lichess::Api`, and the `Reporter` takes `Heltour`. The client still holds every request: [external calls](external-calls.md).

Ports today:

| Port | Defined in | Implemented by |
| --- | --- | --- |
| `Accounts` | `accounts` | `PostgresAccounts` |
| `ChatAccounts`, `Players` | `accounts` | `Heltour` |
| `Subscriptions` | `subscriptions` | `PostgresSubscriptions` |
| `Responses`, `MessageReader` | `responses` | `PostgresResponses`, `ZulipMessageReader` |
| `LeagueChannels` | `league_channels` | `PostgresLeagueChannels` |
| `Rounds` | `scheduling` | `Heltour` |
| `PlayersOf` | `scheduling` | `PostgresAccounts` |
| `FixturesStore`, `PublishedEventsStore`, `RecheckStore` | `game_monitor` | `PostgresFixturesStore`, `PostgresPublishedEventsStore`, `PostgresRecheckStore` |
| `Confirmations` | `commands` | `PostgresConfirmations` |
| `Messenger` | `chat` | `ZulipMessenger` |

Database ports: [data access](data-access.md). Requests to services: [external calls](external-calls.md).

Enforced by `tests/architecture/main.rs`.
