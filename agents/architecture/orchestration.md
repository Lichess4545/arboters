Read this when: one action needs more than one port, such as checking the league site and then recording in our database.
It contains: where cross-port work lives, and an example with its dependency picture.

# Orchestration

- Work that spans ports lives in a domain type or actor: decide, call out, record. It is the one place that knows the order.
- Callers depend on the orchestrator, not on the ports it uses. A caller that only passes a port through to something else should take that something else instead.
- Each port stays unaware of the others. See [ports and adapters](ports-and-adapters.md).

## Example

For example, `accounts::Linking` is built from the `Accounts` and `ChatAccounts` ports. A link asks `Links` whether it is allowed, claims the account on the league site, records it, and releases the claim when recording refuses. Its callers use `Linking`, and neither holds a `ChatAccounts` of its own.

```text
 callers            domain orchestrator      ports                    adapters             outside

 Pages  ─┐                              ┌──> Accounts     <─────── PostgresAccounts ───> Postgres
         ├───────>  accounts::Linking  ─┤
 Linker ─┘                              └──> ChatAccounts <─────── Heltour          ───> heltour
```

Arrows point from what depends to what it depends on.
