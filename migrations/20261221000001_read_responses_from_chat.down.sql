DELETE FROM responses;

ALTER TABLE responses
    ADD COLUMN markdown TEXT NOT NULL CHECK (markdown <> '');
