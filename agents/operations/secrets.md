Read this when: a setting is a token, key, or password.
It contains: how secrets are declared and injected.

# Secrets

- Declare secrets in `secretspec.toml`.
- Inject them only into the process that needs them, with `secretspec run`.
- devenv's secretspec integration stays off in `devenv.yaml`, so secrets never enter the shell.
- Never put secrets in `.env` files, and never commit them.
