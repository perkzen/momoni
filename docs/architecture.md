# Momoni architecture

The Cargo workspace has one executable and four libraries. Only the desktop app depends on GPUI.

| Package | Owns |
| --- | --- |
| `apps/desktop` | Window, clipboard, key picker, browser launch and background scheduling |
| `crates/services` | Session state, authorization workflow, refresh, clearing and checked cash totals |
| `crates/integrations` | Bank registry, provider interfaces and Enable Banking HTTP requests |
| `crates/storage` | SQLite schema, migrations and balance history |
| `crates/core` | EUR amounts in integer cents, parsing, formatting and balance types |

## Add a bank

For a personal EUR cash account supported by Enable Banking, add its SVG to `assets` and one entry to `BANKS` in `crates/integrations/src/lib.rs`. Use a unique stable ID, the provider's exact institution name, the country code, the SVG bytes and the shared provider. The picker, icons, overview and session slots follow registry order. The database uses the stable ID. Keep the ID unchanged if the display name changes.

For another browser-based provider using a local key, define a `Provider` and implement `Authorization` and `CashAccount`. Validate the callback against the pending request before exchanging the code. Return one choice per accessible EUR account. A single choice connects directly. With multiple choices, the user selects which balances to read. A provider with a different credential flow will need an extension to key selection.

## Session flow

1. The desktop asks `Finance::prepare` for a job. Each bank can have only one job in flight.
2. The desktop runs the job on a worker and sends its completion back to `Finance::finish`. The service returns an effect for the client to handle.
3. A successful read appends a balance observation to SQLite and updates the UI snapshot. Each selected account has its own session-local slot, assigned in provider order and reused for every refresh. A failed refresh retains the last known amount for that account. The total is unavailable if an account has never returned a balance. Clearing a bank removes its observations and session state.
4. Closing the app drops the in-memory database. The PEM stays outside the database. Session identifiers, private keys and authorization codes are never stored in SQLite.

Append numbered SQL migrations to `crates/storage/migrations` and register them in order in `MIGRATIONS`. Schema changes and the SQLite user version are committed together.

## Future MCP access

A read-only client can reuse the services crate without GPUI. A separate process would get a separate in-memory database. To share live balances, expose a limited snapshot from the running app through authenticated local IPC or explicitly design persistent storage first. Keep signing keys and bank authorization inside the desktop session.

## Checks

Run `cargo fmt --all --check`, `cargo test --workspace --locked` and `./scripts/macos-app.sh --build-only`. The simulated provider test uses no external account or key.
