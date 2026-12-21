Read this when: you need a league fact, or you are deciding whether arboters or heltour should decide something.
It contains: what heltour decides, what is our data, and when to add an endpoint to heltour.

# Heltour and our data

- For a heltour league, league facts come from heltour's API. When heltour has no endpoint for one, add it to heltour; never copy the fact into arboters.
- Heltour decides about its own records, such as whether a pairing still needs a game. Arboters reports a valid game's link and result, and heltour decides whether the pairing takes them.
- What heltour does not know, such as which Zulip channels take a league's game links, or a league's account rules, is data in our database.

All heltour requests live in the heltour adapter: [external calls](../architecture/external-calls.md).
