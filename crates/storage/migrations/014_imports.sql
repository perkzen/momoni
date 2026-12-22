-- Trade Republic payments come from its CSV export now and live in `activity`.
DROP TABLE statement_activity;
DROP TABLE statement_emails;
DELETE FROM settings WHERE name = 'gmail';
-- The bank connection for Trade Republic is gone, so nothing would update what
-- it saved. The first import starts again with a complete history.
DELETE FROM activity WHERE integration_id = 'trade-republic';
DELETE FROM selections WHERE integration_id = 'trade-republic';
DELETE FROM bank_checks WHERE integration_id = 'trade-republic';
DELETE FROM balance_history WHERE integration_id = 'trade-republic';
