Read this when: you release, deploy, or change the Kubernetes resources or the container image.
It contains: the release command, the workflows, and the KCL manifests.

# Release and deploy

- Releases read the version from conventional commit subjects on `main`: [commits](../contributing/commits.md).
- `release` runs the shared `dull-nix` release command. It sets the `[workspace.package]` version, renders `CHANGELOG.md`, tags `v*`, and pushes. Never edit the version or the changelog by hand.
- The `Release` workflow publishes `ghcr.io/lichess4545/arboters:<version>`, plus `latest` for stable releases, and creates the GitHub release. For stable releases, `Deploy` then pins `deploy/prod/main.k` to the new version.
- `deploy <version>` re-pins production to a version that is already published.
- Kubernetes resources are KCL in `deploy/`. `render-manifests` prints the production YAML. Never hand-write YAML; change the KCL.
- `flake.nix` builds the release and the layered container images, `arboters` and `arboters-migrate`.

Toolchain and Postgres versions: [pins](pins.md).
