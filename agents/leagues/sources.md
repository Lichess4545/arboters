Read this when: code outside `src/heltour/` handles a league, or you add a new kind of league.
It contains: what a league is outside heltour, and why the set of leagues is not fixed.

# League sources

- Heltour is one source of leagues, not the only one.
- Outside `src/heltour/`, a league is `game_monitor::League`: its `league::Source`, which submits its fixtures, and a `league::Key` unique within that source. Never a heltour tag.
- The game monitor never reads the source or the key, and imports nothing from heltour.
- `heltour::league::Tag::monitored` turns a tag into a `League` under heltour's source `"heltour"`, with the tag as its key. `Tag::of_monitored` turns it back, logging a key that is not a tag as an error. They are for code that talks to heltour about a league, such as `heltour/rounds.rs` and the `Reporter`.
- Never assume every league comes from heltour, or that the set of leagues is fixed at startup. Leagues may appear and disappear at runtime.
- Store a league by its `League` in our tables, as `league_channels` and `accounts` do.

The planned next source: [spreadsheet leagues](spreadsheet-leagues.md). Where the code still uses heltour tags: [known deviations](../architecture/known-deviations.md).

Enforced by `tests/architecture/main.rs`.
