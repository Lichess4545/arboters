CREATE TABLE lichess_logins (
    state TEXT PRIMARY KEY CHECK (state <> ''),
    chat_user_id BIGINT NOT NULL CHECK (chat_user_id >= 0),
    chat_user_name TEXT NOT NULL CHECK (chat_user_name <> ''),
    league_source TEXT NOT NULL CHECK (league_source <> ''),
    league_key TEXT NOT NULL CHECK (league_key <> ''),
    league_name TEXT NOT NULL CHECK (league_name <> ''),
    code_verifier TEXT NOT NULL CHECK (code_verifier <> ''),
    expires_at TIMESTAMPTZ NOT NULL
);
