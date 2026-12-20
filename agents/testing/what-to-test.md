Read this when: you are deciding whether a test earns its place, or what a page or reply test should check.
It contains: testing our decisions, not theirs, and testing rules where they are decided.

# What to test

- Tests check decisions arboters makes.
- Never test what heltour, Lichess, Zulip, `serde`, or a library does.
- Do not write a test per field of a payload. Decoding into domain types ([boundaries](../architecture/boundaries.md)) makes a payload of the wrong shape fail to decode or compile.
- Test a rule where it is decided ([one place per rule](../architecture/one-place-per-rule.md)). Page and renderer tests cover rendering only.
