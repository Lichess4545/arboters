Read this when: you add a field, parameter, or return value that holds a domain value.
It contains: newtypes and enums instead of strings and numbers.

# Types

- No stringly typed values. Model domain values as newtypes or enums that validate on construction.
- Define string and number newtypes with `nutype`.
- Build `serde` types for external data from these newtypes and enums: [boundaries](../architecture/boundaries.md).
