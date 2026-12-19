DELETE FROM subscriptions WHERE event = 'game_scheduled';

ALTER TYPE subscription_event RENAME TO subscription_event_with_game_scheduled;

CREATE TYPE subscription_event AS ENUM ('game_started', 'game_finished');

ALTER TABLE subscriptions
    ALTER COLUMN event TYPE subscription_event
    USING event::text::subscription_event;

DROP TYPE subscription_event_with_game_scheduled;
