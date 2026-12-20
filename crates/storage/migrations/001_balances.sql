-- One EUR cash account per integration in the current MVP.
CREATE TABLE balance_history (
    id INTEGER PRIMARY KEY,
    integration_id TEXT NOT NULL,
    observed_at INTEGER NOT NULL DEFAULT (unixepoch()),
    cents INTEGER NOT NULL,
    kind TEXT NOT NULL
) STRICT;
CREATE INDEX balances_by_integration ON balance_history(integration_id, id DESC);
