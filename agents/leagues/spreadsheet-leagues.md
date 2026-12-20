Read this when: your change touches how leagues are found, stored, scheduled, or reported, and you need to know what must stay possible.
It contains: the planned spreadsheet leagues, and what must not get in their way.

# Spreadsheet leagues (planned)

None of this is built yet, but nothing may get in its way.

- Other sources of leagues will exist beside heltour, some created at runtime. The first planned is a spreadsheet leagues actor.
- Someone asks the bot for a new league. The bot gives it a unique name and key, and they point it at a spreadsheet, such as a Google Sheets document, and at the tab that holds its current schedule.
- The actor reads the pairings from it, tells the paired players, lets them schedule their games and writes the schedule back, watches them play, and writes the results back.

Keep it possible by following [sources](sources.md) and [heltour](heltour.md): game watching, notifications, scheduling, and reporting must work for any `League`, whatever its source.
