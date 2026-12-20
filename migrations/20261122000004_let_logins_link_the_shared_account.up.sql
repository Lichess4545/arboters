ALTER TABLE lichess_logins
    DROP COLUMN league_name,
    ALTER COLUMN league_source DROP NOT NULL,
    ALTER COLUMN league_key DROP NOT NULL,
    ADD CONSTRAINT lichess_logins_shared_or_one_league
        CHECK ((league_source IS NULL) = (league_key IS NULL));
