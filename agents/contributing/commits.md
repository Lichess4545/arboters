Read this when: you write a commit message or split work into commits.
It contains: conventional commits, and what each commit in a pull request needs.

# Commits

- Commit subjects on `main` are conventional commits, because releases read the version from them. `feat` asks for a minor bump, other types ask for a patch, and `!` or `BREAKING CHANGE:` asks for a major.
- Pull requests are squash-merged. Commits inside one exist for review: each does one logical thing and passes the gates in [AGENTS.md](../../AGENTS.md).
- An intermediate commit may leave runtime behaviour incomplete. Do not write bridging code for a gap that a later commit in the same pull request closes.
- No AI attribution lines in commits.
