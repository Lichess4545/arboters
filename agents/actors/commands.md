Read this when: you add a chat command, a `help` page, or a domain that answers commands.
It contains: how `Commands` and `Listener` dispatch a command to domains.

# Commands

- The `Commands` actor decides which domains a command is for. It knows no domain's types.
- Each command domain gives `app` a `Listener`, usually from its actor's `listen()`, which pairs a parse function, from an `IncomingMessage` to the domain's own command type, with the actor's `ReplyRecipient`.
- For each command the inbox hands over, `Commands` runs every parse function, asks each match's actor, and joins their answers into one reply.
- An actor answers with `Handling`: `Answered` with its reply, `Contents` with its `Entry` lines of the `help` table of contents, or `Declined`.
- When the answers are only contents, `Commands` lists everyone's commands, then, to a moderator, the moderators', in the order of the listeners. When nothing matches, or every match declines, it points to `help`.
- Each domain reads `help` with `commands::asked_for_help`, answers `help` with its contents, and `help <command>` for its own command with that command's page.
- The domain parses its own wording, and reads small typos with `chat::spelling`. `Commands` never parses for a domain.
