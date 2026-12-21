Read this when: a guide is missing, vague, or wrong, or contradicts another guide or the code you are told to follow.
It contains: fixing a guide as part of the change that found it, and how a guide is written.

# Guides

- Leave the guides better than you found them. A rule that is missing, vague, or contradicted gets fixed in the same pull request as the change that found it, in its own `docs(agents)` commit.
- One topic per guide, short enough to read whole. It opens with two lines, "Read this when:" and "It contains:", and the "Read this when" line is copied into the index in [AGENTS.md](../../AGENTS.md).
- `AGENTS.md` is only an index. Rules live in guides.
- Lead with the general rule, then give arboters' current cases as examples.
- Each rule lives in one guide. Other guides link to it instead of restating it.
- Code that breaks a rule goes in [known deviations](../architecture/known-deviations.md), never as an exception written into the rule.
- When a tool enforces the rule, the guide ends by naming it, as in "Enforced by `tests/architecture/main.rs`."
- Guides describe the code, not the state of the world around it: [diary notes](diary-notes.md).
