CREATE TABLE activity (
    integration_id TEXT NOT NULL,
    account_slot INTEGER NOT NULL,
    event_id TEXT NOT NULL,
    occurred_at INTEGER NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    cents INTEGER NOT NULL,
    settled INTEGER NOT NULL,
    PRIMARY KEY (integration_id, account_slot, event_id)
) STRICT;
