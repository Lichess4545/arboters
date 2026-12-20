CREATE TYPE league_account_sharing AS ENUM ('shared', 'separate');
CREATE TYPE league_unlinking AS ENUM ('allowed', 'forbidden');

CREATE TABLE league_account_rules (
    league_source TEXT NOT NULL CHECK (league_source <> ''),
    league_key TEXT NOT NULL CHECK (league_key <> ''),
    accounts league_account_sharing NOT NULL,
    unlinking league_unlinking NOT NULL,
    PRIMARY KEY (league_source, league_key)
);
