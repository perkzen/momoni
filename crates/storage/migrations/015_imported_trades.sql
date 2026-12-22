-- Shares from the Trade Republic export. The trades of the OTP INR, which the
-- owner types in, stay in `investment_trades`.
CREATE TABLE imported_trades (
    integration_id TEXT NOT NULL,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    isin TEXT NOT NULL,
    traded_on TEXT NOT NULL,
    units INTEGER NOT NULL,
    price INTEGER NOT NULL,
    fee_cents INTEGER NOT NULL,
    unclear INTEGER NOT NULL CHECK (unclear IN (0, 1)),
    PRIMARY KEY (integration_id, id)
);
