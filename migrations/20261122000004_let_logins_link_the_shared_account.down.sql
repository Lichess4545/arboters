DELETE FROM lichess_logins;

ALTER TABLE lichess_logins
    DROP CONSTRAINT lichess_logins_shared_or_one_league,
    ALTER COLUMN league_source SET NOT NULL,
    ALTER COLUMN league_key SET NOT NULL,
    ADD COLUMN league_name TEXT NOT NULL CHECK (league_name <> '');
