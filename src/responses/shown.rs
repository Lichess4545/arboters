use super::model::Response;
use super::phrase::{Extent, Matching, Phrase};
use super::tag::Tagging;

pub fn response_shown(response: &Response) -> String {
    format!(
        "`{}` {}",
        response.id,
        phrase_shown(
            &response.phrase,
            response.matching,
            response.extent,
            response.tagging
        )
    )
}

pub fn phrase_shown(
    phrase: &Phrase,
    matching: Matching,
    extent: Extent,
    tagging: Tagging,
) -> String {
    let options: Vec<&str> = [
        (matching == Matching::ExactCase).then_some("exact-case"),
        (extent == Extent::WholeMessage).then_some("whole-message"),
        (tagging == Tagging::Required).then_some("when-tagged"),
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
