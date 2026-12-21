Read this when: you write a pull request title or body.
It contains: how changes land, the title, the AI disclosure line, and the check that enforces them.

# Pull requests

- Every change lands through a pull request against `main`.
- The title is a [conventional commit](commits.md), because it becomes the squash-merge subject that releases read.
- Follow [AI_POLICY.md](../../AI_POLICY.md).
- The body ends with exactly this line, and says nothing else about AI:

  Written with the help of Claude Code, but the Human Author takes both credit and blame for anything in this PR

- Pull requests from forks are exempt from the closing line; contributors follow AI_POLICY.md in their own words.
- No "Generated with" footer or other attribution.
- Describe the change, not the world around it: [diary notes](diary-notes.md).
- The `Pull request` workflow checks the title, the closing line, and diary notes in the body and commits; check an open pull request locally with `gh pr view --json title,body | ci/pull-request.nu origin/main..HEAD`.
