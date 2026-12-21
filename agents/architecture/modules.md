Read this when: you add a module, or a `use crate::…` from one domain into another.
It contains: screaming architecture, public surfaces, and which way dependencies point, with no cycles.

# Modules

- Name top-level modules for domains, for what the system does, never for frameworks or layers such as `models` or `services`.
- A module's public surface is small and re-exported from `foo.rs` with `pub use`. Other modules import from there, not from its private files.
- Dependencies point inward: adapters depend on the domains whose ports they implement, and domains never depend on adapters. For example, the heltour adapter imports the `scheduling` port it implements, and `scheduling` never imports heltour.
- No cycles between modules. If two modules need each other, the concept they share belongs in one of them, or in a port the inner one defines.
- A module that depends on nothing else in the crate holds vocabulary: types, ports, and pure functions, never I/O. An adapter is never such a module, because it depends on the ports it implements.
- `chat` depends on nothing else in the crate. Keep it that way.
- A domain imports another domain only for a type it uses in its own decisions. No scattershot `use crate::…` to borrow a helper; move the helper to the module that owns the concept.
- Before handing work back, read the branch's new `use crate::…` lines and check that each one points inward.

Why surfaces stay small: [isolation](isolation.md). What each module owns: [layout](../layout.md). File layout inside a module: [files](../style/files.md).

Enforced by `tests/architecture/main.rs`.
