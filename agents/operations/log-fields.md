Read this when: you choose the name of a field in a log event.
It contains: one field name for each concept arboters logs.

# Log fields

Use these names; add a row here before you log a new concept.

| Field | What it holds |
| --- | --- |
| `error` | The error's own message, `%error` |
| `error.cause` | Its source chain, `telemetry::cause_of(&error)` |
| `chat_user_id` | A chat user's id |
| `lichess_user` | One Lichess account, when it is not a game's player |
| `white`, `black` | The Lichess accounts playing a game, a fixture, or a pairing |
| `league_source`, `league_key` | One league, by its source and key; a heltour tag is the key of source `heltour` |
| `leagues` | Several leagues, `source/key` each, from `telemetry::listed` |
| `league_site_user` | The chat user id the league site links a Lichess account to |
| `game_id` | A Lichess game's id |
| `game_event` | Whether a game started or finished |
| `subscription_event` | What a subscription asked to be told about |
| `fixtures_id`, `fixtures_ids` | One stored set of fixtures, or several |
| `games` | How many games or fixtures |
| `watched_users` | How many Lichess users a stream connection or the monitor watches |
| `retry_in_seconds` | How long until the next attempt, in seconds |
| `service` | The service a health check checks: `Postgres`, `Heltour`, `Lichess`, `Zulip` |
| `postgres`, `heltour`, `lichess`, `zulip` | A service's state when health changes: `available`, `unavailable`, `needs_a_person`, or `unchecked` |
| `lichess_token_owner` | The Lichess account that owns our token |
| `pairing_result`, `refusal`, `breach` | What arboters reported to a league, why the league declined it, or why arboters did not report it |
| `scheduled_at` | When a game is scheduled |
| `conversation` | Where a chat message goes |
| `proposer` | The domain whose proposed command awaits a confirmation |
| `response_id` | A saved response's id |
| `response_bot` | The configured name of a bot that saved responses answer as |
| `responses`, `dropped_responses` | How many saved responses moved with a topic, or were dropped as duplicates |
| `zulip_message_id`, `zulip_event_id`, `zulip_queue_id`, `zulip_channel_id` | Zulip's own ids |
| `zulip_request` | The Zulip API request, named as its function in the Zulip adapter |
| `zulip_messages`, `skipped_messages` | How many messages a read of a topic returned, and how many of them were skipped as never answers |

Never use `level`, `target`, `timestamp`, `message`, or `span` as a field name: they are the JSON line's own keys.
