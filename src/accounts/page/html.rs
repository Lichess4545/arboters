use std::collections::{BTreeMap, BTreeSet};

use maud::{DOCTYPE, Markup, PreEscaped, html};

use super::Outcome;
use crate::accounts::{
    AccountsPage, Holding, LeagueSiteStatus, LinkOutcome, PageLink, PageToken, Row, Slot, Unlinking,
};
use crate::chat::ChatUser;
use crate::lichess;
use crate::lichess_api::Lichess;

struct Stylesheet {
    href: &'static str,
    integrity: &'static str,
}

const STYLESHEETS: [Stylesheet; 8] = [
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/basecoat-css@1.1.0/dist/basecoat.cdn.min.css",
        integrity: "sha384-pGk605ml41MkC5v6mwKQprSH7YgU5ZhqFrTH+liRoLfHsuOg7bGreN2+Dcb63/Ur",
    },
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/@fontsource/alegreya@5.3.1/latin-400.css",
        integrity: "sha384-TP+Le3Y3eVZSbCmVn26wmN72p1GXzLGwcUlZ0v1MKgLjgNzuTcb157HadlEFb9HB",
    },
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/@fontsource/alegreya@5.3.1/latin-400-italic.css",
        integrity: "sha384-pJBAcBdp5np0NyqIK6fx6HYhW4qZ/BWWZ82x88OLxpqG9xn1qBFrgbEfWEXgelCO",
    },
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/@fontsource/alegreya@5.3.1/latin-700.css",
        integrity: "sha384-lYD7nkB1hxEKJJmw29834Dmmde0X7Dw1phphpSxB3o1S6qY/8eJs+XLm7vnj3uZ9",
    },
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/@fontsource/alegreya-sans@5.3.1/latin-400.css",
        integrity: "sha384-RV4jiF8cBeKZT43RoNJ4hR+FZqPjWTF6onw3Wrvli2qCZoLL3Ym3W79d+Tghgt3z",
    },
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/@fontsource/alegreya-sans@5.3.1/latin-500.css",
        integrity: "sha384-j0aq6lwZDv3LIj+SW0M94joWJ77i4HOcbTXHtmhvC1+AiKDlnKtJPhzVqSMzJz2g",
    },
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/@fontsource/alegreya-sans@5.3.1/latin-700.css",
        integrity: "sha384-dtmGB1boc15Bpkr5X6J0kvdRC4Rb43YFUb5QPFICxWMTGMMP+pK+UEnzJnaZj6DW",
    },
    Stylesheet {
        href: "https://cdn.jsdelivr.net/npm/@fontsource/alegreya-sans-sc@5.3.1/latin-500.css",
        integrity: "sha384-dnEq46DgL6W+E1SNxxF5/HW8UWSj3WaEndkR1p7vSLr/RWwKOwLLo7y/v6dmoQ9w",
    },
];

const THEME: &str = include_str!("theme.css");
const LAYOUT: &str = include_str!("page.css");

const FOLLOW_DARK_MODE: &str = "const dark = matchMedia('(prefers-color-scheme: dark)');\
const follow = () => document.documentElement.classList.toggle('dark', dark.matches);\
follow();\
dark.addEventListener('change', follow);";

const SIGN_IN: &str = "Sign in with Lichess";
const SIGN_IN_WITH_ANOTHER: &str = "Sign in with another Lichess account";
const UNLINK: &str = "Unlink";
const UNLINKING_FORBIDDEN: &str = "This league does not allow unlinking.";
const UNLINKING_FORBIDDEN_BY_SOME: &str = "Not every league sharing it allows unlinking.";
const NOT_LINKED: &str = "Not linked";
const ONE_ACCOUNT_SHARED: &str = "One Lichess account is shared by every league, except those listed as allowing a separate account.";
const SHARED_ACCOUNT: &str = "Shared account";
const SEPARATE_ACCOUNT: &str = "Allows a separate account";
const UNLINK_TO_CHANGE: &str = "To change an account, unlink it first.";
const LINKED_ON_LEAGUE_SITE: &str = "Linked on the league site";
const LINKED_TO_ANOTHER_ON_LEAGUE_SITE: &str =
    "The league site links it to someone else. Contact a moderator.";
const LEAGUE_SITE_UNCHECKED: &str = "Couldn't check the league site right now.";

fn page(title: &str, body: &Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="referrer" content="no-referrer";
                title { (title) }
                @for stylesheet in &STYLESHEETS {
                    link rel="stylesheet" href=(stylesheet.href) integrity=(stylesheet.integrity) crossorigin="anonymous";
                }
                style { (PreEscaped(THEME)) }
                style { (PreEscaped(LAYOUT)) }
                script { (PreEscaped(FOLLOW_DARK_MODE)) }
            }
            body {
                main {
                    div class="card" {
                        header {
                            h1 { (title) }
                        }
                        section { (body) }
                    }
                }
            }
        }
    }
}

pub fn accounts(
    owner: &ChatUser,
    token: &PageToken,
    accounts_page: &AccountsPage,
    lichess: &Lichess,
) -> Markup {
    let rows = &accounts_page.rows;
    page(
        &format!("Lichess accounts of {}", owner.name),
        &html! {
            div class="alert" {
                h2 { "Accounts you link here are linked to " (owner.name) }
                section { p { "If you are not " (owner.name) ", close this page." } }
            }
            p {
                (ONE_ACCOUNT_SHARED)
                @if rows.iter().any(unlinkable) { " " (UNLINK_TO_CHANGE) }
            }
            table class="table" {
                thead {
                    tr {
                        th { "League" }
                        th { "Lichess account" }
                        th { "Actions" }
                    }
                }
                tbody {
                    @for row in rows { (league_row(token, row, &accounts_page.league_site, lichess)) }
                }
            }
        },
    )
}

const fn unlinkable(row: &Row) -> bool {
    matches!(
        row.holding(),
        Holding::Linked {
            unlinking: Unlinking::Allowed,
            ..
        }
    )
}

fn league_row(
    token: &PageToken,
    row: &Row,
    league_site: &BTreeMap<lichess::UserId, LeagueSiteStatus>,
    lichess: &Lichess,
) -> Markup {
    let slot = row.slot();
    html! {
        tr {
            td {
                @match row {
                    Row::Shared { leagues, .. } => {
                        div { (leagues.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")) }
                        div class="rule" { (SHARED_ACCOUNT) }
                    }
                    Row::Separate { league, .. } => {
                        div { (league.name) }
                        div class="rule" { (SEPARATE_ACCOUNT) }
                    }
                }
            }
            @match row.holding() {
                Holding::Linked { account, unlinking } => {
                    td {
                        a href=(lichess.profile(account)) { (account) }
                        @if let Some(status) = league_site.get(account) {
                            (league_site_status(account, *status))
                        }
                    }
                    td { div class="actions" { (linked_action(token, row, &slot, *unlinking)) } }
                }
                Holding::Empty { usable } => {
                    td class="not-linked" { (NOT_LINKED) }
                    td { (empty_actions(token, &slot, usable)) }
                }
            }
        }
    }
}

fn league_site_status(account: &lichess::UserId, status: LeagueSiteStatus) -> Markup {
    match status {
        LeagueSiteStatus::Linked => html! { div class="league-site" { (LINKED_ON_LEAGUE_SITE) } },
        LeagueSiteStatus::HeldByAnother => attention(LINKED_TO_ANOTHER_ON_LEAGUE_SITE),
        LeagueSiteStatus::OldSlackAccount => attention(&old_slack_account(account)),
        LeagueSiteStatus::Unchecked => {
            html! { div class="league-site" { (LEAGUE_SITE_UNCHECKED) } }
        }
    }
}

fn attention(note: &str) -> Markup {
    html! { div class="alert" data-variant="destructive" { h2 { (note) } } }
}

fn linked_action(token: &PageToken, row: &Row, slot: &Slot, unlinking: Unlinking) -> Markup {
    match (unlinking, row) {
        (Unlinking::Allowed, _) => unlink(token, slot),
        (Unlinking::Forbidden, Row::Shared { .. }) => forbidden(UNLINKING_FORBIDDEN_BY_SOME),
        (Unlinking::Forbidden, Row::Separate { .. }) => forbidden(UNLINKING_FORBIDDEN),
    }
}

fn forbidden(note: &str) -> Markup {
    html! { span class="unlinking-forbidden" { (note) } }
}

fn empty_actions(token: &PageToken, slot: &Slot, usable: &BTreeSet<lichess::UserId>) -> Markup {
    html! {
        div class="actions" {
            @for account in usable {
                (use_account(token, slot, account))
            }
            @if usable.is_empty() {
                (sign_in(slot, SIGN_IN, Variant::Primary))
            } @else {
                (sign_in(slot, SIGN_IN_WITH_ANOTHER, Variant::Outline))
            }
        }
    }
}

fn slot_fields(slot: &Slot) -> Markup {
    match slot {
        Slot::Shared => html! {
            input type="hidden" name="slot" value="shared";
        },
        Slot::Separate(league) => html! {
            input type="hidden" name="slot" value="separate";
            input type="hidden" name="source" value=(league.source);
            input type="hidden" name="key" value=(league.key);
        },
    }
}

#[derive(Clone, Copy)]
enum Variant {
    Primary,
    Outline,
}

impl Variant {
    const fn name(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Outline => "outline",
        }
    }
}

fn sign_in(slot: &Slot, label: &str, variant: Variant) -> Markup {
    html! {
        form method="post" {
            (slot_fields(slot))
            button class="btn" data-variant=(variant.name()) type="submit" { (label) }
        }
    }
}

fn use_account(token: &PageToken, slot: &Slot, account: &lichess::UserId) -> Markup {
    html! {
        form method="post" action=(format!("{token}/use")) {
            (slot_fields(slot))
            input type="hidden" name="account" value=(account);
            button class="btn" data-variant=(Variant::Primary.name()) type="submit" { "Use " (account) }
        }
    }
}

fn unlink(token: &PageToken, slot: &Slot) -> Markup {
    html! {
        form method="post" action=(format!("{token}/unlink")) {
            (slot_fields(slot))
            button class="btn" data-variant=(Variant::Outline.name()) type="submit" { (UNLINK) }
        }
    }
}

pub fn outcome(
    outcome: &Outcome,
    slot: &Slot,
    owner: &ChatUser,
    back: Option<&PageLink>,
) -> Markup {
    let (title, explanation) = match outcome {
        Outcome::Link(LinkOutcome::Linked(new)) => ("Account linked", format!("Your Lichess account {} is linked to {}.", new.account(), owner.name)),
        Outcome::Link(LinkOutcome::AlreadyLinked) => ("Already linked", already_linked(slot).to_owned()),
        Outcome::Link(LinkOutcome::NotOffered) => ("Not linked", "That league is no longer open for linking, so nothing changed.".to_owned()),
        Outcome::Link(LinkOutcome::OwnedByAnother) => ("Not linked", "That Lichess account is linked to someone else. Ask a moderator if it's yours.".to_owned()),
        Outcome::Link(LinkOutcome::OwnedByAnotherOnLeagueSite(account)) => ("Not linked", held_by_another(account)),
        Outcome::Link(LinkOutcome::OldSlackAccountOnLeagueSite(account)) => ("Not linked", old_slack_account(account)),
        Outcome::Link(LinkOutcome::LeagueSiteUnavailable) => ("Not linked", "We couldn't reach the league site, so nothing changed. Please try again later.".to_owned()),
        Outcome::NotSignedIn => ("Not signed in", "You didn't sign in with Lichess, so nothing changed.".to_owned()),
        Outcome::LichessFailed => ("Something went wrong", "Lichess didn't tell us which account you signed in with, so nothing changed. Please try again.".to_owned()),
    };
    page(
        title,
        &html! {
            p { (explanation) }
            @match back {
                Some(back) => div class="actions" { a class="btn" href=(back.url) { "Back to your accounts" } },
                None => p { "To see your accounts, send the bot " code { "link" } " in a direct message." },
            }
        },
    )
}

fn held_by_another(account: &lichess::UserId) -> String {
    format!("The league site links {account} to someone else. Contact a moderator.")
}

fn old_slack_account(account: &lichess::UserId) -> String {
    format!(
        "The league site still has an old Slack account for {account}. Contact a moderator to update it."
    )
}

const fn already_linked(slot: &Slot) -> &'static str {
    match slot {
        Slot::Shared => {
            "You already have a shared Lichess account linked, so nothing changed. To change it, unlink it first."
        }
        Slot::Separate(_) => {
            "That league already has a Lichess account linked, so nothing changed. To change it, unlink it first."
        }
    }
}

pub fn expired() -> Markup {
    page(
        "This link has expired",
        &html! {
            p { "Send the bot " code { "link" } " in a direct message for a new one." }
        },
    )
}

pub fn failed() -> Markup {
    page(
        "Something went wrong",
        &html! {
            p { "Please try again later." }
        },
    )
}
