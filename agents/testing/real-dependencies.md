Read this when: a test needs the database, a port, or something to stand in for one.
It contains: integration over unit tests, the real database, and the limits on test doubles.

# Real dependencies

- Prefer integration tests.
- Test data-access code against the real database with `#[sqlx::test]`.
- Test code that uses a data-access layer against the real one too, not a stand-in.
- Never write an in-memory reimplementation of a data-access layer: it drifts from the SQL.
- A test double is acceptable only for a failure that cannot be produced for real. It only answers, or records what it was sent; it never reimplements behaviour.
- Test a domain type that uses an external service against the real adapter talking to a local fake server: `accounts/linking/tests.rs` builds `Linking` from `PostgresAccounts` and a `Heltour` pointed at a fake heltour. See [external services](external-services.md).
