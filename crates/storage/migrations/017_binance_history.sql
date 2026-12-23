-- How the coins at Binance were bought, to know what they cost. Amounts are
-- exact decimals as text. Disconnecting deletes everything.
CREATE TABLE binance_moves (
    id TEXT PRIMARY KEY,
    -- Milliseconds since 1970.
    at INTEGER NOT NULL,
    got TEXT,
    got_amount TEXT,
    gave TEXT,
    gave_amount TEXT,
    fee TEXT,
    fee_amount TEXT,
    -- What `got` cost. Zero for a reward, missing when unknown.
    eur TEXT
) STRICT;
CREATE TABLE binance_history (
    -- One list at Binance, such as trades of one pair.
    source TEXT PRIMARY KEY,
    -- Where the next check continues.
    next INTEGER NOT NULL,
    -- Binance does not share this list with the key.
    refused INTEGER NOT NULL CHECK(refused IN (0, 1))
) STRICT;
