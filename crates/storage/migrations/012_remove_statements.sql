-- Trade Republic payments come from its own connection now, not from emails.
DROP TABLE statement_activity;
DROP TABLE statement_emails;
DELETE FROM settings WHERE name = 'gmail';
