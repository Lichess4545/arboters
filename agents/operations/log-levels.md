Read this when: you choose the level of a log event.
It contains: what error, warn, info, debug, and trace mean in arboters.

# Log levels

- `error`: arboters lost something and a person should look: a database read or write failed, data from Lichess or heltour could not be decoded, or the process is stopping.
- `warn`: a service failed or refused, and arboters retries or carries on without it: a request failed, Lichess rate limited us, a chat message was not delivered.
- `info`: a decision or a change of state worth counting: fixtures stored, a game event published, a game reported to heltour, a command answered, an account linked, health changed, a stream connected.
- `debug`: detail that explains an info line, once per poll or per delivery: a notification delivered, the leagues read, finished games rechecked.
- `trace`: what repeats for every game on every pass, such as a game event already published.

The default filter is `info,arboters=debug`; `RUST_LOG` overrides it.
