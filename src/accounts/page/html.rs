use std::collections::BTreeSet;

use maud::{DOCTYPE, Markup, PreEscaped, html};

use super::{Offer, Outcome, Row, Slot};
use crate::accounts::{PageLink, PageToken, Unlinking};
use crate::chat::ChatUser;
use crate::game_monitor::League;
use crate::lichess;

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
const NOT_LINKED: &str = "Not linked";
const ONE_ACCOUNT_EACH: &str = "Link one Lichess account to each league. Leagues use the same account unless they allow a separate one.";
const UNLINK_TO_CHANGE: &str = "To change an account, unlink it first.";
const NOTHING_TO_LINK: &str =
    "No league is open for linking right now, and you have no Lichess accounts linked.";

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

pub fn accounts(owner: &ChatUser, token: &PageToken, rows: &[Row]) -> Markup {
    page(
        &format!("Lichess accounts of {}", owner.name),
        &html! {
            div class="alert" {
                h2 { "Accounts you link here are linked to " (owner.name) }
                section { p { "If you are not " (owner.name) ", close this page." } }
            }
            @if rows.is_empty() {
                p { (NOTHING_TO_LINK) }
            } @else {
                p {
                    (ONE_ACCOUNT_EACH)
                    @if any_unlinkable(rows) { " " (UNLINK_TO_CHANGE) }
                }
                (leagues(token, rows))
            }
        },
    )
}

fn any_unlinkable(rows: &[Row]) -> bool {
    rows.iter().any(|row| {
        matches!(
            row.slot,
            Slot::Linked {
                unlinking: Unlinking::Allowed,
                ..
            }
        )
    })
}

fn leagues(token: &PageToken, rows: &[Row]) -> Markup {
    html! {
        table class="table" {
            thead {
                tr {
                    th { "League" }
                    th { "Lichess account" }
                    th { "Actions" }
                }
            }
            tbody {
                @for row in rows {
                    tr {
                        td { (row.name) }
                        @match &row.slot {
                            Slot::Linked { profile, unlinking } => {
                                td { a href=(profile.url) { (profile.account) } }
                                td { div class="actions" { (linked_league_action(token, &row.league, *unlinking)) } }
                            }
                            Slot::Empty(offer) => {
                                td class="not-linked" { (NOT_LINKED) }
                                td { (empty_league_actions(token, &row.league, offer)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn linked_league_action(token: &PageToken, league: &League, unlinking: Unlinking) -> Markup {
    match unlinking {
        Unlinking::Allowed => unlink(token, league),
        Unlinking::Forbidden => {
            html! { span class="unlinking-forbidden" { (UNLINKING_FORBIDDEN) } }
        }
    }
}

fn empty_league_actions(token: &PageToken, league: &League, offer: &Offer) -> Markup {
    html! {
        div class="actions" {
            @for account in &offer.accounts {
                (use_account(token, league, account))
            }
            @if offer.sign_in {
                @if offer.accounts.is_empty() {
                    (sign_in(league, SIGN_IN, Variant::Primary))
                } @else {
                    (sign_in(league, SIGN_IN_WITH_ANOTHER, Variant::Outline))
                }
            }
        }
    }
}

fn league_fields(league: &League) -> Markup {
    html! {
        input type="hidden" name="source" value=(league.source);
        input type="hidden" name="key" value=(league.key);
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

fn sign_in(league: &League, label: &str, variant: Variant) -> Markup {
    html! {
        form method="post" {
            (league_fields(league))
            button class="btn" data-variant=(variant.name()) type="submit" { (label) }
        }
    }
}

fn use_account(token: &PageToken, league: &League, account: &lichess::UserId) -> Markup {
    html! {
        form method="post" action=(format!("{token}/use")) {
            (league_fields(league))
            input type="hidden" name="account" value=(account);
            button class="btn" data-variant=(Variant::Primary.name()) type="submit" { "Use " (account) }
        }
    }
}

fn unlink(token: &PageToken, league: &League) -> Markup {
    html! {
        form method="post" action=(format!("{token}/unlink")) {
            (league_fields(league))
            button class="btn" data-variant=(Variant::Outline.name()) type="submit" { (UNLINK) }
        }
    }
}

pub fn outcome(outcome: &Outcome, owner: &ChatUser, back: Option<&PageLink>) -> Markup {
    let (title, explanation) = match outcome {
        Outcome::Linked(account) => ("Account linked", format!("Your Lichess account {account} is linked to {}.", owner.name)),
        Outcome::AlreadyLinked => ("Already linked", "That league already has a Lichess account linked, so nothing changed. To change it, unlink it first.".to_owned()),
        Outcome::NotShared { signed_in, league, shared } => ("Not linked", format!("{league} uses the same Lichess account as your other leagues: {}. You signed in as {signed_in}, so it was not linked.", either(shared))),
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

fn either(accounts: &BTreeSet<lichess::UserId>) -> String {
    accounts
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" or ")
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
