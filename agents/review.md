Read this when: you review a pull request against these guides.
It contains: how to pick the guides a change needs, how to score their judged rules, the checklist, and the rules tools enforce.

# Review

## Pick the guides

- List the files the change touches, with `git diff --name-only origin/main...HEAD`.
- Read each guide's "Read this when" line in [AGENTS.md](../AGENTS.md#guides). Keep a guide when the diff does what its line describes.
- [Scope](architecture/scope.md) and [evidence](contributing/evidence.md) apply to every change.

## Score the rules

- Score each checklist rule whose guide you kept as followed, broken, or not applicable.
- Cite a file and line from the diff for followed and broken. Give not applicable one reason.
- For a broken rule, say what the guide asks instead.
- New code that copies a [known deviation](architecture/known-deviations.md) breaks the rule. A deviation the diff does not touch is not applicable.
- Do not judge a rule a tool enforces.

## Checklist

- [Isolation](architecture/isolation.md): files the change touches outside the module it is about follow from a deliberate change to that module's surface; nothing public goes unused outside its module; what crosses a boundary is typed.
- [Orchestration](architecture/orchestration.md): callers depend on the orchestrator, never on a port they only pass through to it.
- [One place per rule](architecture/one-place-per-rule.md): each rule is decided once, in the domain; pages, replies, and adapters decide nothing.
- [Scope](architecture/scope.md): nothing is built that the change does not need, and no script or tool nobody asked for.
- [Actor responsibility](actors/responsibility.md): each actor owns one whole job, subscribes itself, and delivers its own output.
- [Crash-only membership](actors/crash-only.md): every actor and task `app` starts joins the `tokio::select!` in `app::run`, with its own "stopped unexpectedly" message.
- [Boundaries](architecture/boundaries.md): external data is decoded in the adapter into domain types, and the domain has no branch for impossible data.
- [Doubles only answer](testing/real-dependencies.md): a test double stands in only for a failure that cannot be produced for real, and only answers or records.
- [What to test](testing/what-to-test.md): tests check decisions arboters makes, where they are decided, never what a service or library does.
- [Spreadsheet leagues stay possible](leagues/spreadsheet-leagues.md): the change works for any `League`, whatever its source, including one created at runtime.
- [Evidence](contributing/evidence.md): every reliance on how Zulip, Lichess, heltour, or a library behaves is backed by its docs, its source, or a test against a fake server.
- [Method naming](style/methods.md): each method does one thing, and its name says what.
- [Metric labels](operations/metrics.md): every label value comes from a bounded set, never a user, game, message, path, URL, or error text.

## Enforced by tools

Enforced now:

- `cargo fmt --check`, and clippy's levels in `Cargo.toml` and `clippy.toml`, including `mod_module_files`: [lints](style/lints.md), [files](style/files.md).
- Clippy's disallowed lists in `clippy.toml`, each sanctioned use carrying an `#[expect]` that names its guide or [known deviation](architecture/known-deviations.md): [lints](style/lints.md).
  - No detached `tokio::spawn` or `std::thread::spawn`: [long-running work](actors/long-running-work.md).
  - No HTTP client built outside the one shared builder: [external calls](architecture/external-calls.md).
  - No `std::env::var` outside the config loader and OpenTelemetry's check: [configuration](operations/configuration.md).
  - No `thread_local!` or `task_local!`: [dependency injection](architecture/dependency-injection.md).
- `ci/nixpkgs-pin.nu`: [pins](operations/pins.md).
- `cargo sqlx prepare --check`: [database](operations/database.md).
- `ci/pull-request.nu`: the title, the closing line, and diary notes: [pull requests](contributing/pull-requests.md), [diary notes](contributing/diary-notes.md).

Enforced by the architecture test:

- Dependencies point inward: [modules](architecture/modules.md).
- An adapter never names another port: [ports and adapters](architecture/ports-and-adapters.md).
- SQL only in the data-access layer: [data access](architecture/data-access.md).
- Concrete `ActorRef` only in `app`: [messages](actors/messages.md).
- `commands` imports no domain: [commands](actors/commands.md).
- Heltour tags and leagues stay inside `src/heltour/`: [sources](leagues/sources.md).
- No inline `mod tests`: [where tests live](testing/where-tests-live.md).
- No comments but a docs link: [comments](style/comments.md).
- No banned jargon in names: [names](style/names.md).
