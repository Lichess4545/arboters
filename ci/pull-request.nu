#!/usr/bin/env -S nu --stdin

const CONVENTIONAL_TITLE = '^(build|chore|ci|docs|feat|fix|perf|refactor|revert|style|test)(\([^()]+\))?!?: \S'
const DISCLOSURE = 'Written with the help of Claude Code, but the Human Author takes both credit and blame for anything in this PR'
const DIARY_NOTES = [
  '\buntil then\b'
  '\bneeds? [^.]*\b(deployed|merged|released)\b'
  '\bonce [^.]*\b(is|are) (deployed|merged|released)\b'
  '\bnot yet (deployed|merged|released)\b'
  '\bfollow-?up (pr|pull request)\b'
]

def problem [message: string]: nothing -> string {
  if ($env.GITHUB_ACTIONS? == 'true') { $"::error::($message)" } else { $message }
}

def title-problems [title: string]: nothing -> list<string> {
  if ($title =~ $CONVENTIONAL_TITLE) { [] } else {
    [$"the title is not a conventional commit with one of the release types: ($title)"]
  }
}

def disclosure-problems [body: string]: nothing -> list<string> {
  let closing = $body | str trim --right | lines | last
  if ($closing == $DISCLOSURE) { [] } else { [$"the body does not end with the line: ($DISCLOSURE)"] }
}

def diary-notes [text: string]: nothing -> list<record<line: int, text: string>> {
  let pattern = $"\(?i\)($DIARY_NOTES | str join '|')"
  $text | lines | enumerate
  | where {|row| $row.item =~ $pattern }
  | each {|row| {line: ($row.index + 1), text: $row.item} }
}

def body-problems [body: string]: nothing -> list<string> {
  diary-notes $body | each {|note| $"the body has a diary note on line ($note.line): ($note.text)" }
}

def commit-problems [range: string]: nothing -> list<string> {
  git rev-list $range | lines | each {|commit|
    let message = git log -1 --format=%B $commit
    diary-notes $message | each {|note|
      $"commit ($commit | str substring 0..<12) has a diary note on line ($note.line): ($note.text)"
    }
  } | flatten
}

def main [range: string] {
  let pull_request = $in | from json
  let title = $pull_request.title? | default ''
  let body = $pull_request.body? | default '' | str replace --all "\r" ''
  let from_fork = $pull_request.from_fork? | default false
  let problems = [
    ...(title-problems $title)
    ...(if $from_fork { [] } else { disclosure-problems $body })
    ...(body-problems $body)
    ...(commit-problems $range)
  ]
  $problems | each {|message| print --stderr (problem $message) }
  if ($problems | is-not-empty) { exit 1 }
}
