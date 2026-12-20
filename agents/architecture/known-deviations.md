Read this when: you find code that breaks a rule in these guides and wonder whether it is precedent.
It contains: the places where the code breaks a rule today.

# Known deviations

These are not precedent. Do not copy them; fix one when you work in it.

Where clippy enforces the rule a deviation breaks, the deviation carries an `#[expect(...)]` whose `reason` quotes its line here: [lints](../style/lints.md). Fixing one removes its `#[expect]`.

- **Long-running work in tasks, not actors.** `app` runs the heltour sync (`heltour::sync::keep_in_sync`), the finished games recheck (`game_monitor::recheck::keep_rechecking`), and the HTTP server with `tokio::spawn`, and their tests run the sync and the recheck the same way. `app` watches their handles, so a stop still ends the process. [Long-running work](../actors/long-running-work.md)
- **Detached timer tasks.** `HealthCheck::check_every_interval` and `complete_when_ended` in `game_monitor/monitor.rs` spawn tasks with no handle that tell their own actor through a weak reference. `app` also starts `Linking::fill_league_site` with a `tokio::spawn` whose handle it drops. [Long-running work](../actors/long-running-work.md)
- **A rule decided in an adapter.** `heltour/chat_accounts.rs` decides `Holder::ThisChatUser` by comparing heltour's id with the chat user's id, which belongs in `accounts`. [One place per rule](one-place-per-rule.md)
- **Heltour tags outside `src/heltour/`.** `subscriptions` stores a league subscription as a `heltour::league::Tag`, and the `Notifier` notifies only in heltour leagues. [Sources](../leagues/sources.md)
- **Leagues found through heltour.** `SubscriptionCommands`, `LeagueChannelCommands`, `RuleCommands`, and `Scheduler` find a written league in heltour's `ActiveLeagues`, so only a heltour league can be named in a command.
- **Test doubles for more than failures.** The `Notifier`, `Status`, `Responder`, and `Scheduler` tests use a `RecordingMessenger` for every delivery, and `testing::LeagueSite` answers as heltour for a held or empty account, not only for an unreachable one. [Real dependencies](../testing/real-dependencies.md)
