Read this when: one action needs more than one port, such as checking the league site and then recording in our database.
It contains: where cross-port work lives, and the account linking example with its dependency picture.

# Orchestration

- Work that spans ports lives in a domain type or actor: decide, call out, record. It is the one place that knows the order.
- Callers depend on the orchestrator, not on the ports it uses. A caller that only passes a port through to something else should take that something else instead.
- Each port stays unaware of the others. See [ports and adapters](ports-and-adapters.md).

## Example: account linking

`accounts::Linking` is built from `Accounts` and `ChatAccounts`. A link asks `Links` whether it is allowed, claims the account on the league site, records it through `Accounts`, and releases a claim it just made when recording refuses. An unlink records it, then releases the freed account on the league site. It also claims accounts the league site holds for nobody, when the account page is viewed and once at startup, and gives the page each account's league-site status. The account page (`Pages`) and the `Linker` actor call `Linking`; neither holds a `ChatAccounts` of its own.

```text
 callers            domain orchestrator      ports                    adapters             outside

 Pages  ─┐                              ┌──> Accounts     <─────── PostgresAccounts ───> Postgres
         ├───────>  accounts::Linking  ─┤
 Linker ─┘                              └──> ChatAccounts <─────── Heltour          ───> heltour
```

Arrows point from what depends to what it depends on. `Pages` also uses `Accounts` directly for its page tokens and pending logins, which involve no other port.
