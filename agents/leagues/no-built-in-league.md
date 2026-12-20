Read this when: you are about to write a league's name, tag, account, URL, time control, or rule into code, config, or a default.
It contains: why nothing about a particular league is built in, and where league facts come from instead.

# Nothing about a particular league is built in

- Arboters runs against any heltour, Lichess account, and Zulip organization.
- Never hard-code, default, or configure Lichess4545 specifics: account names, league tags, time controls, variants, rated rules, URLs, or lists of them.
- League facts come from the league's source. For a heltour league that is heltour's API: [heltour](heltour.md).
- Limits Lichess itself enforces per account, such as how many users one stream connection may watch, may be mirrored.
