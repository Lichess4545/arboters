Read this when: you add a migration, regenerate `.sqlx/`, or reset the local database.
It contains: migrations, the database commands, and `.sqlx/`.

# Database

- Migrations live in `migrations/` and are reversible: each has an `up` and a `down`.
- `db-migrate` runs them, `db-new-migration <name>` adds a reversible pair, and `db-reset` rebuilds the database.
- `db-prepare` regenerates `.sqlx/` after any query or schema change. Builds use `SQLX_OFFLINE=true`.

Where SQL may live: [data access](../architecture/data-access.md).
