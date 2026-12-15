use maud::{DOCTYPE, Markup, html};

use super::Row;
use crate::chat::ChatUser;

const BASECOAT: &str = "https://cdn.jsdelivr.net/npm/basecoat-css@1.1.0/dist/basecoat.cdn.min.css";
const BASECOAT_INTEGRITY: &str =
    "sha384-pGk605ml41MkC5v6mwKQprSH7YgU5ZhqFrTH+liRoLfHsuOg7bGreN2+Dcb63/Ur";
const NOT_LINKED: &str = "Not linked";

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

pub fn accounts(owner: &ChatUser, rows: &[Row]) -> Markup {
    page(
        &format!("Lichess accounts of {}", owner.name),
        &html! {
            p { "The Lichess account " strong { (owner.name) } " plays each league with." }
            p { "If you are not " (owner.name) ", close this page." }
            table class="table" {
                thead {
                    tr {
                        th { "League" }
                        th { "Lichess account" }
                    }
                }
                tbody {
                    @for row in rows {
                        tr {
                            td { (row.name) }
                            td {
                                @match &row.account {
                                    Some(account) => (account),
                                    None => (NOT_LINKED),
                                }
                            }
                        }
                    }
                }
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
