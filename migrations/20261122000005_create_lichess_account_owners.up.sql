CREATE TABLE lichess_account_owners (
    lichess_user_id TEXT PRIMARY KEY CHECK (lichess_user_id <> '' AND lichess_user_id = lower(lichess_user_id)),
    chat_user_id BIGINT NOT NULL CHECK (chat_user_id >= 0),
    UNIQUE (lichess_user_id, chat_user_id)
);

CREATE TEMPORARY TABLE linked_accounts_of_users AS
SELECT chat_user_id, lichess_user_id FROM shared_accounts
UNION
SELECT chat_user_id, lichess_user_id FROM league_accounts;

DO $$
DECLARE
    linked_by_several TEXT;
BEGIN
    SELECT string_agg(format('%s (chat users %s)', lichess_user_id, chat_users), ', ' ORDER BY lichess_user_id)
    INTO linked_by_several
    FROM (
        SELECT lichess_user_id, string_agg(chat_user_id::TEXT, ', ' ORDER BY chat_user_id) AS chat_users
        FROM linked_accounts_of_users
        GROUP BY lichess_user_id
        HAVING count(*) > 1
    ) AS several;
    IF linked_by_several IS NOT NULL THEN
        RAISE EXCEPTION 'Lichess accounts linked by more than one chat user: %', linked_by_several;
    END IF;
END
$$;

INSERT INTO lichess_account_owners (lichess_user_id, chat_user_id)
SELECT lichess_user_id, chat_user_id FROM linked_accounts_of_users;

DROP TABLE linked_accounts_of_users;

ALTER TABLE shared_accounts
    ADD CONSTRAINT shared_accounts_owned_account
    FOREIGN KEY (lichess_user_id, chat_user_id)
    REFERENCES lichess_account_owners (lichess_user_id, chat_user_id);

ALTER TABLE league_accounts
    ADD CONSTRAINT league_accounts_owned_account
    FOREIGN KEY (lichess_user_id, chat_user_id)
    REFERENCES lichess_account_owners (lichess_user_id, chat_user_id);
