Read this when: code outside `src/heltour/` handles a league, or you add a new kind of league.
It contains: what a league is outside heltour, and why the set of leagues is not fixed.

# League sources

- Heltour is one source of leagues, not the only one.
- Outside `src/heltour/`, a league is a `League`: its source, which submits its fixtures, and a key unique within that source. Never a heltour tag.
- The game monitor never reads the source or the key, and imports nothing from heltour.
- A heltour tag becomes a `League` under the source `heltour`, with the tag as its key, and turns back only in code that talks to heltour about that league.
- Never assume every league comes from heltour, or that the set of leagues is fixed at startup. Leagues may appear and disappear at runtime.
- Store a league by its `League` in our tables.

The planned next source: [spreadsheet leagues](spreadsheet-leagues.md). Where the code still uses heltour tags: [known deviations](../architecture/known-deviations.md).

Enforced by `tests/architecture/main.rs`.
