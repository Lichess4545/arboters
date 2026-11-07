const MENTION: &str = "@**";
const SILENT_MENTION: &str = "@_**";
const SPACED: [char; 4] = ['@', ',', '(', ')'];
const DROPPED: [char; 2] = ['<', '>'];
const TRIMMED: [char; 4] = [':', '.', '/', '-'];

pub fn words_of(text: &str) -> Vec<String> {
    without_mention_markup(text)
        .replace(SPACED, " ")
        .replace(DROPPED, "")
        .split_whitespace()
        .map(trimmed)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn trimmed(word: &str) -> &str {
    let word = word.strip_prefix(TRIMMED).unwrap_or(word);
    word.strip_suffix(TRIMMED).unwrap_or(word)
}

fn without_mention_markup(text: &str) -> String {
    let text = text.replace(SILENT_MENTION, MENTION);
    let mut written = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once(MENTION) {
        written.push_str(before);
        let Some((inside, after)) = after.split_once("**") else {
            written.push_str(MENTION);
            rest = after;
            continue;
        };
        let name = inside.split_once('|').map_or(inside, |(name, _)| name);
        written.push(' ');
        written.push_str(name);
        written.push(' ');
        rest = after;
    }
    written.push_str(rest);
    written
}

#[cfg(test)]
mod tests;
