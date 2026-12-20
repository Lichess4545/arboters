Read this when: you use a code, limit, or magic value that an external system defines.
It contains: named constants for external codes.

# Constants

- Codes from external systems, such as Postgres SQLSTATE classes, are named constants, never bare literals.
- Name a constant after the external docs' own name for it.
- Put one comment beside it linking the docs that list every code, as `health/checks.rs` does for SQLSTATE, with at most a line saying what the link shows.
