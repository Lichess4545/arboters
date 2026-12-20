CREATE TABLE shared_accounts (
    chat_user_id BIGINT PRIMARY KEY CHECK (chat_user_id >= 0),
    lichess_user_id TEXT NOT NULL CHECK (lichess_user_id <> '' AND lichess_user_id = lower(lichess_user_id))
);

CREATE TEMPORARY TABLE shared_league_accounts AS
SELECT linked.chat_user_id, linked.league_source, linked.league_key, linked.lichess_user_id
FROM league_accounts AS linked
LEFT JOIN league_account_rules AS rules
    ON rules.league_source = linked.league_source AND rules.league_key = linked.league_key
WHERE COALESCE(rules.accounts, 'shared') = 'shared';

DO $$
DECLARE
    with_several TEXT;
BEGIN
    SELECT string_agg(format('chat user %s (%s)', chat_user_id, accounts), ', ' ORDER BY chat_user_id)
    INTO with_several
    FROM (
        SELECT chat_user_id, string_agg(DISTINCT lichess_user_id, ', ' ORDER BY lichess_user_id) AS accounts
        FROM shared_league_accounts
        GROUP BY chat_user_id
        HAVING count(DISTINCT lichess_user_id) > 1
    ) AS several;
    IF with_several IS NOT NULL THEN
        RAISE EXCEPTION 'chat users with more than one Lichess account in shared leagues: %', with_several;
    END IF;
END
$$;

INSERT INTO shared_accounts (chat_user_id, lichess_user_id)
SELECT DISTINCT chat_user_id, lichess_user_id FROM shared_league_accounts;

DELETE FROM league_accounts AS linked
USING shared_league_accounts AS shared
WHERE linked.chat_user_id = shared.chat_user_id
    AND linked.league_source = shared.league_source
    AND linked.league_key = shared.league_key;

DROP TABLE shared_league_accounts;
