-- Payments read from emailed statements. They add up over time, so they stay
-- apart from the recent snapshots in activity, which are replaced.
CREATE TABLE statement_activity (
    integration_id TEXT NOT NULL,
    account_slot INTEGER NOT NULL,
    event_id TEXT NOT NULL,
    occurred_at INTEGER NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    cents INTEGER NOT NULL,
    settled INTEGER NOT NULL,
    mcc INTEGER,
    counterparty TEXT,
    counterparty_bank TEXT,
    PRIMARY KEY (integration_id, account_slot, event_id)
) STRICT;
-- What became of each email. Nothing from the email itself is kept here.
CREATE TABLE statement_emails (
    integration_id TEXT NOT NULL,
    label INTEGER NOT NULL,
    email INTEGER NOT NULL,
    outcome TEXT NOT NULL,
    PRIMARY KEY (integration_id, label, email)
) STRICT;
