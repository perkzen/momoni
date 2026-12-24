-- Payments stay after the bank stops sharing them. `history_through` is the last
-- time they were read. `history_from` is set when some days in between were never
-- read: from then on nothing is missing.
ALTER TABLE selections ADD COLUMN history_from INTEGER;
ALTER TABLE selections ADD COLUMN history_through INTEGER;
