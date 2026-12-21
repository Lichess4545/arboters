Read this when: you change what a module exposes, or a change inside one module forces edits in another.
It contains: what isolation means in arboters, and how to check a module and a diff for it.

# Isolation

Isolation comes first. Every other architecture guide serves it.

- Each component has a clearly defined boundary. Its public surface shows exactly where it meets other components, and its types show how.
- A change to a module's internals changes only that module. If reworking how a module does its job forces edits elsewhere, its surface leaks something it should own.
- What crosses a boundary is strongly typed and well defined: port methods, actor messages, and published events, built from newtypes and enums ([types](../style/types.md)). No strings, bare numbers, loose maps, or raw payloads cross.
- Uncertainty and validation happen at the edges. Adapters decode outside data ([boundaries](boundaries.md)), and constructors validate. Inside a module, a value is already valid, so nothing checks it again.
- Fields are private, and callers build and read values through constructors and methods. The exception is a plain value whose fields are its whole contract, such as a message or an event.
- An item no other module uses is private to its module.
- A type belongs to the module whose decisions it serves. A type only one other module uses moves to that module. Shared vocabulary, such as `chat`, holds only what several modules decide with.
- Dependencies point inward, with no cycles between modules ([modules](modules.md)). A domain reaches the outside only through a port it defines ([ports and adapters](ports-and-adapters.md)).

## Checking

- For a module: list every `pub` item, field, and re-export, and grep who uses each one outside the module. Each unused item, field callers reach into, and loosely typed value is a finding.
- For a diff: list the files it touches outside the module it is about. Each one must follow from a deliberate change to that module's surface, never from a change to its internals.

Enforced in part by `tests/architecture/main.rs`, which checks the dependency rules. The rest is judged in review: [review](../review.md).
