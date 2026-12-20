-- Slots are local to a connection. Clearing a bank removes all its history.
ALTER TABLE balance_history ADD COLUMN account_slot INTEGER NOT NULL DEFAULT 0;
DROP INDEX balances_by_integration;
CREATE INDEX balances_by_account ON balance_history(integration_id, account_slot, id DESC);
