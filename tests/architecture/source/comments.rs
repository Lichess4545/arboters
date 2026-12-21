use std::ops::Range;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

#[derive(Debug)]
pub struct Comment {
    pub line: usize,
    pub lines: Vec<String>,
    pub on_own_lines: bool,
    pub next_line: String,
}

#[derive(Debug)]
pub struct Doc {
    pub line: usize,
    pub first_line: String,
    pub has_doc_test: bool,
}

pub fn read(text: &str, tokens: TokenStream) -> (Vec<Comment>, Vec<Doc>) {
    let mut literals = Vec::new();
    let mut doc_lines = Vec::new();
    literals_and_docs(tokens, &mut literals, &mut doc_lines);
    literals.sort_by_key(|literal| literal.start);
    let lines = Lines::new(text);
    let comments = comment_blocks(&lines, &comment_spans(text, &literals));
    (comments, doc_blocks(&lines, doc_lines))
}

fn literals_and_docs(
    tokens: TokenStream,
    literals: &mut Vec<Range<usize>>,
    doc_lines: &mut Vec<(usize, bool)>,
) {
    for tree in tokens {
        match tree {
            TokenTree::Literal(literal) => literals.push(literal.span().byte_range()),
            TokenTree::Group(group) => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                if let (
                    Delimiter::Bracket,
                    [
                        TokenTree::Ident(doc),
                        TokenTree::Punct(equals),
                        TokenTree::Literal(text),
                    ],
                ) = (group.delimiter(), inner.as_slice())
                    && doc == "doc"
                    && equals.as_char() == '='
                {
                    literals.push(text.span().byte_range());
                    doc_lines.push((text.span().start().line, text.to_string().contains("```")));
                } else {
                    literals_and_docs(group.stream(), literals, doc_lines);
                }
            }
            TokenTree::Ident(_) | TokenTree::Punct(_) => {}
        }
    }
}

fn comment_spans(text: &str, literals: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut covered = 0;
    for (start, _) in text.match_indices('/') {
        if start < covered || is_inside(literals, start) {
            continue;
        }
        let rest = text.get(start..).unwrap_or_default();
        let length = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            block_comment_length(rest)
        } else {
            continue;
        };
        spans.push(start..start + length);
        covered = start + length;
    }
    spans
}

fn is_inside(literals: &[Range<usize>], offset: usize) -> bool {
    let after = literals.partition_point(|literal| literal.start <= offset);
    after
        .checked_sub(1)
        .and_then(|index| literals.get(index))
        .is_some_and(|literal| literal.contains(&offset))
}

fn block_comment_length(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let mut depth = 0_usize;
    let mut index = 0;
    while let Some(pair) = bytes.get(index..index + 2) {
        match pair {
            b"/*" => depth += 1,
            b"*/" => depth = depth.saturating_sub(1),
            _ => {
                index += 1;
                continue;
            }
        }
        index += 2;
        if depth == 0 {
            return index;
        }
    }
    rest.len()
}

fn comment_blocks(lines: &Lines<'_>, spans: &[Range<usize>]) -> Vec<Comment> {
    let mut blocks: Vec<Comment> = Vec::new();
    let mut previous_last_line = 0;
    for span in spans {
        let line = lines.line_of(span.start);
        let last_line = lines.line_of(span.end.saturating_sub(1));
        let on_own_line = lines.starts_line(span.start);
        let text = lines
            .slice(span)
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        match blocks.last_mut() {
            Some(block) if on_own_line && block.on_own_lines && line == previous_last_line + 1 => {
                block.lines.push(text);
                block.next_line = lines.text_of(last_line + 1);
            }
            _ => blocks.push(Comment {
                line,
                lines: vec![text],
                on_own_lines: on_own_line,
                next_line: lines.text_of(last_line + 1),
            }),
        }
        previous_last_line = last_line;
    }
    blocks
}

fn doc_blocks(lines: &Lines<'_>, doc_lines: Vec<(usize, bool)>) -> Vec<Doc> {
    let mut docs: Vec<Doc> = Vec::new();
    let mut previous_line = 0;
    for (line, has_doc_test) in doc_lines {
        match docs.last_mut() {
            Some(doc) if line == previous_line + 1 => doc.has_doc_test |= has_doc_test,
            _ => docs.push(Doc {
                line,
                first_line: lines.text_of(line),
                has_doc_test,
            }),
        }
        previous_line = line;
    }
    docs
}

struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(index, _)| index + 1))
            .collect();
        Self { text, starts }
    }

    fn line_of(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset)
    }

    fn start_of(&self, line: usize) -> usize {
        line.checked_sub(1)
            .and_then(|index| self.starts.get(index))
            .copied()
            .unwrap_or(self.text.len())
    }

    fn starts_line(&self, offset: usize) -> bool {
        let start = self.start_of(self.line_of(offset));
        self.slice(&(start..offset)).trim().is_empty()
    }

    fn slice(&self, range: &Range<usize>) -> &'a str {
        self.text.get(range.clone()).unwrap_or_default()
    }

    fn text_of(&self, line: usize) -> String {
        let rest = self.text.get(self.start_of(line)..).unwrap_or_default();
        rest.lines().next().unwrap_or_default().trim().to_owned()
    }
}
