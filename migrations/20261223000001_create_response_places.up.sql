CREATE TABLE response_places (
    response_id BIGINT NOT NULL REFERENCES responses (id) ON DELETE CASCADE,
    channel_id BIGINT NOT NULL CHECK (channel_id >= 0),
    topic TEXT CHECK (topic <> '')
);

CREATE UNIQUE INDEX response_places_unique
    ON response_places (response_id, channel_id, lower(topic)) NULLS NOT DISTINCT;
