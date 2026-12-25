ALTER TABLE responses ADD COLUMN bot_name TEXT CHECK (bot_name <> '');
