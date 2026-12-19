CREATE TYPE league_channel_intent AS ENUM ('games', 'scheduling');

CREATE TABLE league_channels (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    league_source TEXT NOT NULL CHECK (league_source <> ''),
    league_key TEXT NOT NULL CHECK (league_key <> ''),
    intent league_channel_intent NOT NULL,
    channel TEXT NOT NULL CHECK (channel <> ''),
    topic TEXT CHECK (topic <> ''),
    registered_by_user_id BIGINT NOT NULL CHECK (registered_by_user_id >= 0),
    registered_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX league_channels_unique_registration
    ON league_channels (league_source, league_key, intent, lower(channel), lower(topic)) NULLS NOT DISTINCT;

CREATE INDEX league_channels_by_place ON league_channels (intent, lower(channel), lower(topic));
