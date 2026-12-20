Read this when: you create a module file, a submodule, or a settings type.
It contains: `foo.rs` beside `foo/`, and where `Config` lives.

# Files

- Modules are `foo.rs` beside `foo/`, never `foo/mod.rs`. `clippy::mod_module_files` enforces it.
- Settings types are named `Config`, each in its component's own `config.rs`, and are referred to by module path: `health::Config`, `heltour::Config`, `lichess::Config`. Each config can then be checked on its own.
- Tests go in `foo/tests.rs`: [where tests live](../testing/where-tests-live.md).
