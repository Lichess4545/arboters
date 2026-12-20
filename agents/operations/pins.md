Read this when: you update `flake.lock`, `devenv.lock`, the Rust toolchain, or Postgres.
It contains: the nixpkgs and rust-overlay pin, and the Postgres version.

# Pins

- `ci/nixpkgs-pin.sh` requires `flake.lock` and `devenv.lock` to agree on nixpkgs and rust-overlay, so dev, CI, and the container share a toolchain. Update both together.
- devenv requires version 2.4.0 or later (`require_version` in `devenv.yaml`).
- Postgres is pinned to major version 18 in `devenv.nix`. Change it only together with production.
