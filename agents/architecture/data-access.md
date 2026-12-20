Read this when: you add a port backed by Postgres, or decide where a query or a stored fact belongs.
It contains: the data-access layer, where SQL may live, and storing facts once.

# Data access

- No ORMs. A data-access layer is a small trait, the port, plus a Postgres implementation that uses `sqlx` directly with compile-time checked queries.
- SQL lives only in those implementations, their tests, and `migrations/`. Never put it in `devenv.nix` or a script: it skips the domain's validation and copies the schema where nothing checks it.
- Data changes go through the app's own code paths, never ad-hoc SQL.
- Store a fact once and derive the rest. A user's shared Lichess account is one row; the account a user plays a shared league with is derived from it, not copied into every league.
- A transaction may lock and re-check what the domain decided, as `PostgresAccounts::link` does under a lock on the user, so two changes at once cannot break a rule. The rule itself is still decided by the domain type it calls (`Links`).

Migrations and `.sqlx/`: [database](../operations/database.md). Tests: [real dependencies](../testing/real-dependencies.md).

Enforced by `tests/architecture/main.rs`.
