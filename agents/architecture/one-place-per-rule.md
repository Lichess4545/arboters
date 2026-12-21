Read this when: you add a rule, a check, or a page or reply that shows the result of one.
It contains: deciding each rule once, and renderers that only render.

# One place per rule

- Decide each rule in exactly one place, in the domain. For example, `accounts::Links` decides every account rule.
- Renderers only render. Pages and chat replies show what the domain answered and decide nothing.
- Adapters do not decide either: a Postgres implementation calls the domain's decision inside its transaction, and a port implementation translates the answer.
- Test a rule where it is decided: [what to test](../testing/what-to-test.md).
