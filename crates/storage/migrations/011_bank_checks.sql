-- When each bank last answered, so that reopening the app does not use up the
-- few automatic requests a bank allows per day.
CREATE TABLE bank_checks (
    integration_id TEXT PRIMARY KEY,
    checked_at INTEGER NOT NULL,
    limited INTEGER NOT NULL CHECK(limited IN (0, 1)),
    transactions INTEGER NOT NULL CHECK(transactions IN (0, 1))
) STRICT;
-- Trade Republic may use its own connection, which has no such limit.
INSERT INTO bank_checks
SELECT integration_id, max(observed_at), 0,
    EXISTS (SELECT 1 FROM activity a WHERE a.integration_id = b.integration_id)
FROM balance_history b
WHERE integration_id <> 'trade-republic'
    AND integration_id IN (SELECT integration_id FROM selections)
GROUP BY integration_id;
