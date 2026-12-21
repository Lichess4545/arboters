---
name: review-against-guides
description: Scores the current branch's diff against origin/main with the review rubric in agents/review.md and prints a findings list. Use when asked to review a branch or pull request against the arboters guides.
allowed-tools: Read Grep Glob Bash(git diff *) Bash(git log *)
---

## Commits

!`git log --format='%h %s' origin/main..HEAD`

## Changed files

!`git diff --stat origin/main...HEAD`

## Instructions

1. Read `agents/review.md` and follow it.
2. Pick the guides from the changed files above, then read each kept guide in full.
3. Read the diff with `git diff origin/main...HEAD`, file by file, and the surrounding code a rule needs.
4. Score every checklist rule whose guide you kept. Skip the rules the rubric lists as enforced by tools.
5. Print the findings and nothing else:

```text
Guides: <kept guides, comma-separated>

broken          <rule>  <file>:<line>  <what the guide asks instead>
followed        <rule>  <file>:<line>
not applicable  <rule>  <reason>
```

List broken rules first. If the diff is empty, say so and stop.
