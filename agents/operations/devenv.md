Read this when: you need to start services, run arboters, or run a check.
It contains: the devenv services and project commands.

# devenv

- `devenv up` starts the surrounding services (Postgres). It never starts arboters; run that yourself.
- `bacon` runs `check`, `clippy`, `test`, or `run`. Switch jobs with `c`, `t`, and `r`.
- `run-on-zulip` runs migrations, then arboters with its secrets from secretspec. Start the services first with `devenv up -d`. The first run prompts for missing secrets and saves them through your secretspec provider.
- `devenv test` runs the gates listed in [AGENTS.md](../../AGENTS.md).

Database commands: [database](database.md). Release commands: [release and deploy](release-and-deploy.md).
