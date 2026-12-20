CREATE TABLE pending_confirmations (
    message_id BIGINT PRIMARY KEY CHECK (message_id >= 0),
    chat_user_id BIGINT NOT NULL CHECK (chat_user_id >= 0),
    proposals JSONB NOT NULL CHECK (jsonb_typeof(proposals) = 'array' AND proposals <> '[]'),
    expires_at TIMESTAMPTZ NOT NULL
);
