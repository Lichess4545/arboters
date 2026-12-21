Read this when: code seems to need a comment.
It contains: the no-comments rule and its one exception.

# Comments

- Agents write no comments. Names and structure are the documentation; if code needs explaining, rename or split it ([methods](methods.md)).
- Humans add comments sparingly.
- The one exception is a link to the external docs or source that a value comes from: [constants](constants.md).

Enforced by `tests/architecture/main.rs`.
