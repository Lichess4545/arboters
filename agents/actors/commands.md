Read this when: you add a chat command, a `help` page, or a domain that answers commands.
It contains: what a command domain does, and what `Commands` does for it.

# Commands

- `Commands` hands each command to the domains that may answer it, and joins their answers into one reply. It knows no domain's types.
- Each command domain gives `app` a `Listener`, which pairs the domain's parse function with its actor.
- A domain parses its own wording, and reads small typos with `chat`'s spelling helpers. `Commands` never parses for a domain.
- Every domain answers `help` with its lines of the table of contents, and `help <command>` for its own command with that command's page.
- A domain that needs a yes before it acts proposes the action in its answer, and does the work in its own handler when the confirmation arrives. Who may confirm, and for how long, is decided by `Commands`.
