CREATE TABLE account_pages (
    token_sha256 BYTEA PRIMARY KEY CHECK (length(token_sha256) = 32),
    chat_user_id BIGINT NOT NULL CHECK (chat_user_id >= 0),
    chat_user_name TEXT NOT NULL CHECK (chat_user_name <> ''),
    expires_at TIMESTAMPTZ NOT NULL
);
