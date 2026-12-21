Read this when: you find code that breaks a rule in these guides and wonder whether it is precedent.
It contains: the places where the code breaks a rule today.

# Known deviations

These are not precedent. Do not copy them; fix one when you work in it.

Where clippy enforces the rule a deviation breaks, the deviation carries an `#[expect(...)]` whose `reason` quotes its line here: [lints](../style/lints.md). Fixing one removes its `#[expect]`.

Enforced by `tests/architecture/main.rs`, whose `DEVIATIONS` allow-list the breaks below that it detects, by their bold titles, and which checks that each `#[expect]` whose `reason` starts with `known deviation, ` names a bold title here.

- **Long-running work in tasks, not actors.** `app` runs the heltour sync (`heltour::sync::keep_in_sync`) and the HTTP server with `tokio::spawn`, and the sync's tests run it the same way. `app` watches their handles, so a stop still ends the process. [Long-running work](../actors/long-running-work.md)
- **Detached timer tasks.** `HealthCheck::check_every_interval` and `complete_when_ended` in `game_monitor/monitor.rs` spawn tasks with no handle that tell their own actor through a weak reference. `app` also starts `Linking::fill_league_site` with a `tokio::spawn` whose handle it drops. [Long-running work](../actors/long-running-work.md)
- **Domains that call a client directly.** The `GameMonitor`, the `Rechecker`, `GameLinks`, and the account pages take `lichess::Api`. The `Reporter` takes `Heltour`, and `HealthCheck` takes `Heltour`, `lichess::Api`, and `zulip::Api`. Each client still holds every request: [external calls](external-calls.md). [Ports and adapters](ports-and-adapters.md)
- **Module cycles.** `heltour` implements ports of `accounts` and `scheduling`, which find leagues in heltour's `ActiveLeagues` (leagues found through heltour, below). [Modules](modules.md)
- **A rule decided in an adapter.** `heltour/chat_accounts.rs` decides `Holder::ThisChatUser` by comparing heltour's id with the chat user's id, which belongs in `accounts`. [One place per rule](one-place-per-rule.md)
- **Heltour tags outside `src/heltour/`.** `subscriptions` stores a league subscription as a `heltour::league::Tag`, and the `Notifier` notifies only in heltour leagues. [Sources](../leagues/sources.md)
- **Leagues found through heltour.** `SubscriptionCommands`, `LeagueChannelCommands`, `RuleCommands`, and `Scheduler` find a written league in heltour's `ActiveLeagues`, so only a heltour league can be named in a command.
- **Comments that are not a link above a constant.** `game_monitor/recheck/config.rs`, `lichess/game.rs`, and `lichess/api/stream.rs` explain a value and link its source above a field or a method instead of a named constant, and `heltour.rs` opens with a `//!` doc comment that has no doc test. [Comments](../style/comments.md)
- **Test doubles for more than failures.** The `Notifier`, `Status`, `Responder`, and `Scheduler` tests use a `RecordingMessenger` for every delivery, and `testing::LeagueSite` answers as heltour for a held or empty account, not only for an unreachable one. [Real dependencies](../testing/real-dependencies.md)
