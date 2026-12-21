-- Only the bank of the other account is kept. Its number stays a one-way hash.
ALTER TABLE activity ADD COLUMN counterparty_bank TEXT;
