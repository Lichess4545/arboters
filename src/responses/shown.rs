use super::model::Response;
use super::phrase::{Matching, Phrase};

pub fn response_shown(response: &Response) -> String {
    format!(
        "`{}` {}",
        response.id,
        phrase_shown(&response.phrase, response.matching)
    )
}

pub fn phrase_shown(phrase: &Phrase, matching: Matching) -> String {
    match matching {
        Matching::AnyCase => code(phrase),
        Matching::ExactCase => format!("{} (exact case)", code(phrase)),
    }
}

pub fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'"))
}
