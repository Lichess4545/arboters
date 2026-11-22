CREATE TABLE league_accounts (
    chat_user_id BIGINT NOT NULL CHECK (chat_user_id >= 0),
    league_source TEXT NOT NULL CHECK (league_source <> ''),
    league_key TEXT NOT NULL CHECK (league_key <> ''),
    league_name TEXT NOT NULL CHECK (league_name <> ''),
    lichess_user_id TEXT NOT NULL CHECK (lichess_user_id <> '' AND lichess_user_id = lower(lichess_user_id)),
    PRIMARY KEY (chat_user_id, league_source, league_key)
);
