DELETE FROM responses;

DROP INDEX responses_unique_topic;

ALTER TABLE responses
    DROP CONSTRAINT responses_message_or_topic,
    DROP COLUMN source_topic,
    DROP COLUMN source_channel_id,
    ALTER COLUMN source_message_id SET NOT NULL,
    ADD COLUMN markdown TEXT NOT NULL CHECK (markdown <> '');
