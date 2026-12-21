CREATE TYPE sign_up_linking AS ENUM ('automatic', 'waiting', 'by_hand');

CREATE TABLE sign_ups (
    chat_user_id BIGINT PRIMARY KEY CHECK (chat_user_id >= 0),
    announcement_message_id BIGINT CHECK (announcement_message_id >= 0),
    linking sign_up_linking,
    CHECK (announcement_message_id IS NOT NULL OR linking IS NOT NULL)
);
