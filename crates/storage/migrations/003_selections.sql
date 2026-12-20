-- Local slot order matches the selected credentials in one Keychain item per bank.
CREATE TABLE selections (
    integration_id TEXT NOT NULL,
    account_slot INTEGER NOT NULL,
    label TEXT NOT NULL,
    PRIMARY KEY (integration_id, account_slot)
) STRICT;
