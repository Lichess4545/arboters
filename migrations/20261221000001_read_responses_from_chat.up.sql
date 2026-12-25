ALTER TABLE responses
    DROP COLUMN markdown,
    ALTER COLUMN source_message_id DROP NOT NULL,
    ADD COLUMN source_channel_id BIGINT CHECK (source_channel_id >= 0),
    ADD COLUMN source_topic TEXT CHECK (source_topic <> ''),
    ADD CONSTRAINT responses_message_or_topic CHECK (
        (source_message_id IS NOT NULL AND source_channel_id IS NULL AND source_topic IS NULL)
        OR (source_message_id IS NULL AND source_channel_id IS NOT NULL AND source_topic IS NOT NULL)
    );

CREATE UNIQUE INDEX responses_unique_topic
    ON responses (lower(phrase), source_channel_id, lower(source_topic));
