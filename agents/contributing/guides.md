Read this when: you are about to change a file in `agents/` or `AGENTS.md`, or write a new guide.
It contains: the only reasons a guide changes, what never goes in one, and how one is written.

# Guides

Guides hold rules, not a description of the code. A guide changes only when its guidance is wrong or must be improved, never because the code changed how it works.

## When a guide changes

That happens when:

- a maintainer decides a new rule, or changes one;
- work went wrong in a way the guides allowed, and a new or clearer rule is what would have prevented it;
- its example no longer matches the code: replace the example, or drop it;
- a known deviation is found, narrowed, or fixed;
- a tool starts or stops enforcing a rule;
- a module is added, split, or removed, which changes its line in [layout](../layout.md).

Bringing code in line with a guide never needs the guide to change. When a code change forces a guide edit for none of these reasons, the guide is naming code it should not: make the rule general instead of updating the name.

## What never goes in a guide

- Lists of what exists, such as types, messages, channels, ports, actors, files, or sanctioned uses. They live in the code, or in the table of the tool that checks them.
- How one module works inside, or what one change did. That belongs in the code and the pull request.
- A second example of a rule.
- Names of arboters' code, except where the name is the rule itself, such as `app`, `src/testing.rs`, or `telemetry::cause_of`, and in an example.
- The state of the world around the code: [diary notes](diary-notes.md).

## How a guide is written

- One topic, short enough to read whole. It opens with two lines, "Read this when:" and "It contains:", and the "Read this when" line is copied into the index in [AGENTS.md](../../AGENTS.md).
- `AGENTS.md` is only an index. Rules live in guides.
- The general rule comes first. Add an example only when the rule is unclear without it. Mark it as one ("For example, ..."), and take it from code that already follows the rule well and will not change, never from code still being reworked.
- [Known deviations](../architecture/known-deviations.md) name the code they are about, since that is what they record.
- Each rule lives in one guide. Other guides link to it instead of restating it.
- Code that breaks a rule goes in [known deviations](../architecture/known-deviations.md), never as an exception written into the rule.
- When a tool enforces the rule, the guide ends by naming it, as in "Enforced by `tests/architecture/main.rs`."
