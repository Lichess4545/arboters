use super::model::Response;
use super::phrase::{Extent, Matching, Phrase};

pub fn response_shown(response: &Response) -> String {
    format!(
        "`{}` {}",
        response.id,
        phrase_shown(&response.phrase, response.matching, response.extent)
    )
}

pub fn phrase_shown(phrase: &Phrase, matching: Matching, extent: Extent) -> String {
    let options: Vec<&str> = [
        (matching == Matching::ExactCase).then_some("exact-case"),
        (extent == Extent::WholeMessage).then_some("whole-message"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if options.is_empty() {
        code(phrase)
    } else {
        format!("{} ({})", code(phrase), options.join(", "))
    }
}

pub fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'"))
}
