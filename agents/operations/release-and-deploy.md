Read this when: you release, or change the container image or how it is published.
It contains: the release command, the release workflow, and where production's manifests live.

# Release and deploy

- Releases read the version from conventional commit subjects on `main`: [commits](../contributing/commits.md).
- `release` runs the shared `dull-nix` release command. It sets the `[workspace.package]` version, renders `CHANGELOG.md`, tags `v*`, and pushes. Never edit the version or the changelog by hand.
- The `Release` workflow publishes `ghcr.io/lichess4545/arboters:<version>`, plus `latest` for stable releases, and creates the GitHub release.
- Production's Kubernetes manifests live in a separate repository.
- `flake.nix` builds the release and the layered container images, `arboters` and `arboters-migrate`.

Toolchain and Postgres versions: [pins](pins.md).
