ALTER TABLE activity ADD COLUMN mcc INTEGER;
ALTER TABLE activity ADD COLUMN counterparty TEXT;
ALTER TABLE selections ADD COLUMN identity_hash TEXT;
CREATE TABLE category_rules (
 integration_id TEXT NOT NULL, account_slot INTEGER NOT NULL,
 merchant TEXT NOT NULL, direction INTEGER NOT NULL, category TEXT NOT NULL,
 PRIMARY KEY (integration_id,account_slot,merchant,direction)
) STRICT;
