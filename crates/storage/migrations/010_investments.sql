-- The owner's OTP INR. Units and prices are millionths, sales have negative units.
-- Disconnecting a bank keeps these rows. Deleting investments removes them.
CREATE TABLE investment_trades (
    id INTEGER PRIMARY KEY,
    isin TEXT NOT NULL,
    traded_on TEXT NOT NULL,
    units INTEGER NOT NULL CHECK(units <> 0),
    price INTEGER NOT NULL,
    fee_cents INTEGER NOT NULL
) STRICT;
-- A detected deposit is remembered after it is removed, so a sync cannot add it again.
CREATE TABLE investment_cash (
    id INTEGER PRIMARY KEY,
    moved_on TEXT NOT NULL,
    kind TEXT NOT NULL,
    cents INTEGER NOT NULL,
    detected TEXT UNIQUE,
    removed INTEGER NOT NULL DEFAULT 0 CHECK(removed IN (0, 1))
) STRICT;
-- The latest known price of each investment, from the price service or typed in.
CREATE TABLE instruments (
    isin TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    price INTEGER,
    priced_on TEXT,
    checked_on TEXT
) STRICT;
