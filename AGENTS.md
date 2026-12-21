# AGENTS.md

Arboters is a league bot for Zulip, written in Rust, built for Lichess4545 as the successor to Chesster. It watches the Lichess games of each league's pairings, tells the people who subscribed, reports valid games to the league, and lets players link their Lichess accounts and schedule their games. Leagues come from heltour today; other sources will follow.

## Rules for every change

- Top-level modules are named for domains, and dependencies point inward. [modules](agents/architecture/modules.md)
- Domains define ports as traits; an adapter implements them and never calls another port. [ports and adapters](agents/architecture/ports-and-adapters.md)
- Work across ports is ordered in one domain type, and callers depend on it. [orchestration](agents/architecture/orchestration.md)
- Only `app` picks concrete adapters; everything else receives its ports and clients through its constructor. [dependency injection](agents/architecture/dependency-injection.md)
- External data is decoded at the adapter; the domain never models impossible data. [boundaries](agents/architecture/boundaries.md)
- Each rule is decided in one place; pages and replies only render. [one place per rule](agents/architecture/one-place-per-rule.md)
- Build only what is needed. [scope](agents/architecture/scope.md)
- Each actor owns one whole responsibility and talks through `Recipient<M>`. [responsibility](agents/actors/responsibility.md)
- Nothing about a particular league is built in, and heltour is not the only source of leagues. [no built-in league](agents/leagues/no-built-in-league.md), [sources](agents/leagues/sources.md)
- Test against the real database and real adapters; never write an in-memory data-access layer. [real dependencies](agents/testing/real-dependencies.md)
- No comments, plain names, and no stringly typed values. [comments](agents/style/comments.md), [names](agents/style/names.md), [types](agents/style/types.md)
- Check how Zulip, Lichess, heltour, or a library behaves before relying on it. [evidence](agents/contributing/evidence.md)

## Before handing work back

Run everything inside `devenv shell`. These must be clean:

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo nextest run`
- `cargo test --doc`

## Guides

Each guide starts with when to read it. Read only the ones your change needs.

- [layout](agents/layout.md): You need to find which module owns something, or who sends what to whom.
- [review](agents/review.md): You review a pull request against these guides.

### architecture

- [isolation](agents/architecture/isolation.md): You change what a module exposes, or a change inside one module forces edits in another.
- [modules](agents/architecture/modules.md): You add a module, or a `use crate::…` from one domain into another.
- [ports-and-adapters](agents/architecture/ports-and-adapters.md): A domain needs something from outside the process: a database, an external service, or chat.
- [orchestration](agents/architecture/orchestration.md): One action needs more than one port, such as checking the league site and then recording in our database.
- [dependency-injection](agents/architecture/dependency-injection.md): You add a constructor, a new actor, or change how `app` builds things.
- [boundaries](agents/architecture/boundaries.md): You decode a payload from Lichess, heltour, Zulip, the database, or a form.
- [external-calls](agents/architecture/external-calls.md): You add or change a request to Lichess, heltour, or Zulip.
- [data-access](agents/architecture/data-access.md): You add a port backed by Postgres, or decide where a query or a stored fact belongs.
- [one-place-per-rule](agents/architecture/one-place-per-rule.md): You add a rule, a check, or a page or reply that shows the result of one.
- [scope](agents/architecture/scope.md): You are deciding how much to build, or whether to add a script, API, or helper.
- [known-deviations](agents/architecture/known-deviations.md): You find code that breaks a rule in these guides and wonder whether it is precedent.

### actors

- [responsibility](agents/actors/responsibility.md): You add an actor, or add work to an existing one.
- [messages](agents/actors/messages.md): One actor needs to send to, ask, or follow another.
- [long-running-work](agents/actors/long-running-work.md): You need a loop, a timer, a poll, or a stream that runs for the life of the process.
- [crash-only](agents/actors/crash-only.md): You handle an actor or task that stops, or add one to `app`.
- [commands](agents/actors/commands.md): You add a chat command, a `help` page, or a domain that answers commands.

### leagues

- [no-built-in-league](agents/leagues/no-built-in-league.md): You are about to write a league's name, tag, account, URL, time control, or rule into code, config, or a default.
- [sources](agents/leagues/sources.md): Code outside `src/heltour/` handles a league, or you add a new kind of league.
- [heltour](agents/leagues/heltour.md): You need a league fact, or you are deciding whether arboters or heltour should decide something.
- [spreadsheet-leagues](agents/leagues/spreadsheet-leagues.md): Your change touches how leagues are found, stored, scheduled, or reported, and you need to know what must stay possible.

### testing

- [where-tests-live](agents/testing/where-tests-live.md): You add a test file or a doc test.
- [real-dependencies](agents/testing/real-dependencies.md): A test needs the database, a port, or something to stand in for one.
- [external-services](agents/testing/external-services.md): You test an adapter for Lichess, heltour, or Zulip, or code that calls one.
- [what-to-test](agents/testing/what-to-test.md): You are deciding whether a test earns its place, or what a page or reply test should check.

### style

- [comments](agents/style/comments.md): Code seems to need a comment.
- [constants](agents/style/constants.md): You use a code, limit, or magic value that an external system defines.
- [names](agents/style/names.md): You name a module, type, trait, function, or file.
- [types](agents/style/types.md): You add a field, parameter, or return value that holds a domain value.
- [methods](agents/style/methods.md): A function grows past one idea, or you write logic a reviewer must follow.
- [files](agents/style/files.md): You create a module file, a submodule, or a settings type.
- [lints](agents/style/lints.md): Clippy or rustc warns, or you want to suppress a lint.

### operations

- [configuration](agents/operations/configuration.md): You add or change a setting.
- [secrets](agents/operations/secrets.md): A setting is a token, key, or password.
- [telemetry](agents/operations/telemetry.md): You log, trace, or record a metric.
- [log-fields](agents/operations/log-fields.md): You choose the name of a field in a log event.
- [log-levels](agents/operations/log-levels.md): You choose the level of a log event.
- [probes](agents/operations/probes.md): You touch `/livez`, `/readyz`, or what the health check reads.
- [devenv](agents/operations/devenv.md): You need to start services, run arboters, or run a check.
- [database](agents/operations/database.md): You add a migration, regenerate `.sqlx/`, or reset the local database.
- [release-and-deploy](agents/operations/release-and-deploy.md): You release, or change the container image or how it is published.
- [pins](agents/operations/pins.md): You update `flake.lock`, `devenv.lock`, the Rust toolchain, or Postgres.

### contributing

- [commits](agents/contributing/commits.md): You write a commit message or split work into commits.
- [pull-requests](agents/contributing/pull-requests.md): You write a pull request title or body.
- [diary-notes](agents/contributing/diary-notes.md): You are about to write "needs X deployed", "until then", or any other status note.
- [improving-an-area](agents/contributing/improving-an-area.md): You rework an existing module to bring it in line with these guides, rather than adding a feature.
- [evidence](agents/contributing/evidence.md): You are about to rely on how Zulip, Lichess, heltour, or a library behaves.
