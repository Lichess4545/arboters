use std::collections::BTreeSet;

use maud::{DOCTYPE, Markup, html};

use super::{Outcome, Row};
use crate::accounts::{PageLink, PageToken};
use crate::chat::ChatUser;
use crate::game_monitor::League;
use crate::lichess;

const BASECOAT: &str = "https://cdn.jsdelivr.net/npm/basecoat-css@1.1.0/dist/basecoat.cdn.min.css";
const BASECOAT_INTEGRITY: &str =
    "sha384-pGk605ml41MkC5v6mwKQprSH7YgU5ZhqFrTH+liRoLfHsuOg7bGreN2+Dcb63/Ur";
const SIGN_IN: &str = "Sign in with Lichess";
const SIGN_IN_WITH_ANOTHER: &str = "Sign in with another Lichess account";
const UNLINK: &str = "Unlink";

fn page(title: &str, body: &Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="referrer" content="no-referrer";
                title { (title) }
                link rel="stylesheet" href=(BASECOAT) integrity=(BASECOAT_INTEGRITY) crossorigin="anonymous";
            }
            body {
                main {
                    div class="card" {
                        header {
                            h2 { (title) }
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
    rows: &[Row],
    linked: &BTreeSet<lichess::UserId>,
) -> Markup {
    page(
        &format!("Lichess accounts of {}", owner.name),
        &html! {
            p { "Every Lichess account you link here is linked to " strong { (owner.name) } ". If you are not " (owner.name) ", close this page." }
            p { "Link a Lichess account to each league by signing in with Lichess, or with an account you have already linked. To change one, unlink it first." }
            table class="table" {
                thead {
                    tr {
                        th { "League" }
                        th { "Lichess account" }
                        th {}
                    }
                }
                tbody {
                    @for row in rows {
                        tr {
                            td { (row.name) }
                            @match &row.account {
                                Some(account) => {
                                    td { (account) }
                                    td { (unlink(token, &row.league)) }
                                }
                                None => {
                                    td { (sign_in(&row.league, sign_in_label(linked))) }
                                    td {
                                        @for account in linked {
                                            (use_account(token, &row.league, account))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
    )
}

fn league_fields(league: &League) -> Markup {
    html! {
        input type="hidden" name="source" value=(league.source);
        input type="hidden" name="key" value=(league.key);
    }
}

fn sign_in_label(linked: &BTreeSet<lichess::UserId>) -> &'static str {
    if linked.is_empty() {
        SIGN_IN
    } else {
        SIGN_IN_WITH_ANOTHER
    }
}

fn sign_in(league: &League, label: &str) -> Markup {
    html! {
        form method="post" {
            (league_fields(league))
            button class="btn" type="submit" { (label) }
        }
    }
}

fn use_account(token: &PageToken, league: &League, account: &lichess::UserId) -> Markup {
    html! {
        form method="post" action=(format!("{token}/use")) {
            (league_fields(league))
            input type="hidden" name="account" value=(account);
            button class="btn" data-variant="outline" type="submit" { "Use " (account) }
        }
    }
}

fn unlink(token: &PageToken, league: &League) -> Markup {
    html! {
        form method="post" action=(format!("{token}/unlink")) {
            (league_fields(league))
            button class="btn" data-variant="outline" type="submit" { (UNLINK) }
        }
    }
}

pub fn outcome(outcome: &Outcome, owner: &ChatUser, back: Option<&PageLink>) -> Markup {
    let (title, explanation) = match outcome {
        Outcome::Linked(account) => ("Account linked", format!("Your Lichess account {account} is linked to {}.", owner.name)),
        Outcome::AlreadyLinked => ("Already linked", "That league already has a Lichess account linked, so nothing changed. To change it, unlink it first.".to_owned()),
        Outcome::NotSignedIn => ("Not signed in", "You didn't sign in with Lichess, so nothing changed.".to_owned()),
        Outcome::LichessFailed => ("Something went wrong", "Lichess didn't tell us which account you signed in with, so nothing changed. Please try again.".to_owned()),
    };
    page(
        title,
        &html! {
            p { (explanation) }
            @match back {
                Some(back) => a class="btn" href=(back.url) { "Back to your accounts" },
                None => p { "To see your accounts, send the bot " code { "link" } " in a direct message." },
            }
        },
    )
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
