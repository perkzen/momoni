-- Coins at Binance. The one account row exists while a key is connected; the
-- key itself is only in Keychain. Amounts and EUR prices are exact decimals as
-- text, because a coin can have 18 of them. Disconnecting deletes everything.
CREATE TABLE binance_account (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    updated_at INTEGER,
    -- Binance wants no request before this time.
    retry_at INTEGER,
    -- Kinds of Earn that Binance did not share.
    left_out TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE TABLE binance_coins (
    asset TEXT PRIMARY KEY,
    amount TEXT NOT NULL,
    -- Missing when Binance has no way to price the coin in EUR.
    price TEXT
) STRICT;
