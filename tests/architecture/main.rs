mod source;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use Dependency::{To, Within};
use source::{Comment, Source, SourceFile, Target, TestModule};

static SOURCE: LazyLock<Result<Source, Report>> = LazyLock::new(|| Source::read().map_err(Report));

const APP: &str = "app";

const USED_BY_EVERY_MODULE: &[&str] = &["telemetry"];

const DEPENDENCIES: &[(&str, &[Dependency])] = &[
    ("chat", &[]),
    ("lichess", &[]),
    ("commands", &[To("chat")]),
    ("game_monitor", &[To("lichess"), To("health")]),
    ("health", &[To("heltour"), To("lichess"), To("zulip")]),
    (
        "heltour",
        &[
            To("chat"),
            To("game_monitor"),
            To("lichess"),
            To("accounts"),
            To("scheduling"),
        ],
    ),
    (
        "subscriptions",
        &[
            To("chat"),
            To("commands"),
            To("game_monitor"),
            To("heltour"),
            To("league_games"),
            To("lichess"),
            To("scheduling"),
        ],
    ),
    ("responses", &[To("chat"), To("commands")]),
    (
        "accounts",
        &[
            To("chat"),
            To("commands"),
            To("game_monitor"),
            To("lichess"),
            Within("scheduling", "src/accounts/players_of"),
            Within("heltour", "src/accounts/rule_commands"),
        ],
    ),
    (
        "league_channels",
        &[
            To("chat"),
            To("commands"),
            To("game_monitor"),
            To("heltour"),
        ],
    ),
    (
        "scheduling",
        &[
            To("chat"),
            To("commands"),
            To("game_monitor"),
            To("heltour"),
            To("league_channels"),
            To("lichess"),
        ],
    ),
    (
        "league_games",
        &[
            To("chat"),
            To("game_monitor"),
            To("heltour"),
            To("league_channels"),
            To("lichess"),
        ],
    ),
    ("signups", &[To("accounts"), To("chat")]),
    ("status", &[To("chat"), To("game_monitor"), To("health")]),
    ("zulip", &[To("chat"), To("responses")]),
    ("telemetry", &[]),
];

const POSTGRES_ADAPTERS: &[&str] = &[
    "src/accounts/postgres",
    "src/commands/postgres",
    "src/game_monitor/stores/fixtures",
    "src/game_monitor/stores/published_events",
    "src/game_monitor/stores/rechecks",
    "src/league_channels/postgres",
    "src/responses/postgres",
    "src/signups/postgres",
    "src/subscriptions/postgres",
];

const HTTP_ADAPTERS: &[&str] = &[
    "src/accounts/page",
    "src/heltour/api",
    "src/heltour/chat_accounts",
    "src/heltour/players",
    "src/heltour/rounds",
    "src/zulip",
];

const QUERIES_BESIDE_POSTGRES_ADAPTERS: &[&str] = &["src/health/checks"];

const HELTOUR: &str = "heltour";

const TALK_TO_HELTOUR_ABOUT_A_LEAGUE: &[&str] = &["src/league_games.rs"];

const HELTOUR_LEAGUE_TYPES: &[&[&str]] = &[
    &["heltour", "League"],
    &["heltour", "league", "League"],
    &["heltour", "league", "Tag"],
];

const BANNED_WORDS: &[&str] = &[
    "Repository",
    "Manager",
    "Service",
    "Handler",
    "Helper",
    "Impl",
    "Wrapper",
    "Factory",
    "Wire",
];

const DIRECT_DESCRIPTIONS: &[DirectDescription] = &[
    DirectDescription {
        file: "src/app/telemetry.rs",
        name: "SERVICE_NAME",
        reason: "OpenTelemetry's `service.name`",
    },
    DirectDescription {
        file: "src/health.rs",
        name: "service",
        reason: "Postgres, heltour, Lichess, or Zulip, the services it checks",
    },
    DirectDescription {
        file: "src/health/metrics.rs",
        name: "service",
        reason: "Postgres, heltour, Lichess, or Zulip, the services whose health it records",
    },
    DirectDescription {
        file: "src/status.rs",
        name: "REPOSITORY",
        reason: "Cargo's package `repository`",
    },
    DirectDescription {
        file: "src/status.rs",
        name: "service",
        reason: "Postgres, heltour, Lichess, or Zulip, the services it reports on",
    },
    DirectDescription {
        file: "src/telemetry/metrics.rs",
        name: "service",
        reason: "heltour, Lichess, or Zulip, the services whose requests it measures",
    },
];

const KNOWN_DEVIATIONS: &str = "agents/architecture/known-deviations.md";

const DEVIATION_REASON: &str = "known deviation, ";

const DEVIATIONS: &[Deviation] = &[
    Deviation {
        listed_as: "Heltour tags outside `src/heltour/`.",
        rule: Rule::HeltourLeagueTypes,
        breaks: &[
            ("src/subscriptions.rs", "Tag"),
            ("src/subscriptions/commands.rs", "Tag"),
            ("src/subscriptions/model.rs", "Tag"),
            ("src/subscriptions/notifier.rs", "Tag"),
            ("src/subscriptions/postgres.rs", "Tag"),
        ],
    },
    Deviation {
        listed_as: "Leagues found through heltour.",
        rule: Rule::HeltourLeagueTypes,
        breaks: &[
            ("src/accounts/rule_commands.rs", "League"),
            ("src/scheduling/league_choice.rs", "League"),
            ("src/scheduling/players.rs", "League"),
            ("src/scheduling/replies.rs", "League"),
            ("src/scheduling/scheduler.rs", "League"),
            ("src/subscriptions/commands.rs", "League"),
        ],
    },
    Deviation {
        listed_as: "Comments that are not a link above a constant.",
        rule: Rule::Comments,
        breaks: &[
            (
                "src/game_monitor/recheck/config.rs",
                "// Lichess asks clients to wait a minute after a 429:",
            ),
            (
                "src/heltour.rs",
                "//! League concepts as heltour defines them in `heltour/tournament/models.py`.",
            ),
            (
                "src/lichess/api/stream.rs",
                "// The games-by-users stream spec types rating as an integer:",
            ),
            (
                "src/lichess/game.rs",
                "// Lichess moved game pages from /<id> to /game/<id> in October 2026; bare links now 301 there.",
            ),
            (
                "src/lichess/game.rs",
                "// Lichess game ratings are integers (lila `rating: Option[IntRating]`, an opaque Int):",
            ),
        ],
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Dependencies,
    AdapterIsolation,
    ActorRefs,
    Queries,
    TestModules,
    Comments,
    BannedNames,
    HeltourLeagueTypes,
}

impl Rule {
    const fn statement(self) -> &'static str {
        match self {
            Self::Dependencies => {
                "a module imports only the modules its row in `DEPENDENCIES` allows"
            }
            Self::AdapterIsolation => {
                "an adapter names no port of a domain other than the ones it implements"
            }
            Self::ActorRefs => {
                "concrete `ActorRef` types appear only in `app` and for an actor's reference to itself"
            }
            Self::Queries => "`sqlx` queries live only in the Postgres implementations",
            Self::TestModules => {
                "tests live in `foo/tests.rs`, declared in `foo.rs` with `#[cfg(test)] mod tests;`"
            }
            Self::Comments => {
                "code has no comments but a link above a constant, and doc comments only with a doc test"
            }
            Self::BannedNames => "names carry no jargon such as `Manager` or `Handler`",
            Self::HeltourLeagueTypes => {
                "outside `heltour`, `app`, and the `Reporter`, which talks to heltour about a league, a league is `game_monitor::League`, never a heltour type"
            }
        }
    }

    const fn guide(self) -> &'static str {
        match self {
            Self::Dependencies => "agents/architecture/modules.md",
            Self::AdapterIsolation => "agents/architecture/ports-and-adapters.md",
            Self::ActorRefs => "agents/actors/messages.md",
            Self::Queries => "agents/architecture/data-access.md",
            Self::TestModules => "agents/testing/where-tests-live.md",
            Self::Comments => "agents/style/comments.md",
            Self::BannedNames => "agents/style/names.md",
            Self::HeltourLeagueTypes => "agents/leagues/sources.md",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Dependency {
    To(&'static str),
    Within(&'static str, &'static str),
}

impl Dependency {
    fn allows(self, file: &str, target: &str) -> bool {
        match self {
            To(module) => module == target,
            Within(module, files) => module == target && is_within(file, files),
        }
    }
}

#[derive(Debug)]
struct DirectDescription {
    file: &'static str,
    name: &'static str,
    reason: &'static str,
}

impl DirectDescription {
    fn names(&self, file: &SourceFile, name: &str) -> bool {
        self.file == file.path && self.name == name
    }
}

#[derive(Debug)]
struct Deviation {
    listed_as: &'static str,
    rule: Rule,
    breaks: &'static [(&'static str, &'static str)],
}

#[derive(Debug, Clone, Copy)]
struct Excuse {
    listed_as: &'static str,
    file: &'static str,
    names: &'static str,
}

impl Excuse {
    fn covers(self, found: &Break) -> bool {
        self.file == found.file && self.names == found.names
    }
}

fn excuses_for(rule: Rule) -> Vec<Excuse> {
    DEVIATIONS
        .iter()
        .filter(|deviation| deviation.rule == rule)
        .flat_map(|deviation| {
            deviation.breaks.iter().map(|&(file, names)| Excuse {
                listed_as: deviation.listed_as,
                file,
                names,
            })
        })
        .collect()
}

#[derive(Debug)]
struct Break {
    file: String,
    line: usize,
    names: String,
    detail: String,
}

impl Break {
    fn new(file: &SourceFile, line: usize, names: &str, detail: String) -> Self {
        Self {
            file: file.path.clone(),
            line,
            names: names.to_owned(),
            detail,
        }
    }
}

#[test]
fn modules_import_only_the_modules_the_layout_lists() -> Result<(), Report> {
    check(Rule::Dependencies, dependency_breaks)
}

#[test]
fn adapters_name_only_the_ports_of_the_domains_they_implement() -> Result<(), Report> {
    check(Rule::AdapterIsolation, adapter_breaks)
}

#[test]
fn concrete_actor_refs_appear_only_in_app_or_for_an_actor_itself() -> Result<(), Report> {
    check(Rule::ActorRefs, actor_ref_breaks)
}

#[test]
fn queries_live_only_in_postgres_adapters() -> Result<(), Report> {
    check(Rule::Queries, query_breaks)
}

#[test]
fn tests_live_beside_the_code() -> Result<(), Report> {
    check(Rule::TestModules, test_module_breaks)
}

#[test]
fn comments_are_links_above_constants_or_doc_tests() -> Result<(), Report> {
    check(Rule::Comments, comment_breaks)
}

#[test]
fn names_carry_no_jargon() -> Result<(), Report> {
    check(Rule::BannedNames, banned_name_breaks)
}

#[test]
fn heltour_league_types_stay_in_heltour() -> Result<(), Report> {
    check(Rule::HeltourLeagueTypes, heltour_league_breaks)
}

#[test]
fn every_deviation_is_listed_in_known_deviations() -> Result<(), Report> {
    let listed = known_deviations()?;
    let mut report = String::new();
    for deviation in DEVIATIONS {
        if !listed.contains(&format!("**{}**", deviation.listed_as)) {
            let _ = writeln!(
                report,
                "{KNOWN_DEVIATIONS} has no line titled **{}**",
                deviation.listed_as
            );
        }
    }
    Report::unless_empty(report)
}

#[test]
fn every_deviation_an_expect_names_is_listed_in_known_deviations() -> Result<(), Report> {
    let source = SOURCE.as_ref().map_err(Clone::clone)?;
    let listed = known_deviations()?.to_lowercase();
    let mut report = String::new();
    for file in &source.files {
        for expectation in &file.expectations {
            let Some(title) = deviation_named_by(&expectation.reason) else {
                continue;
            };
            if !listed.contains(&format!("**{title}.**")) {
                let _ = writeln!(
                    report,
                    "{}:{}: `#[expect]` names the known deviation \"{title}\", but {KNOWN_DEVIATIONS} has no line titled so",
                    file.path, expectation.line
                );
            }
        }
    }
    Report::unless_empty(report)
}

fn known_deviations() -> Result<String, Report> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(KNOWN_DEVIATIONS);
    fs::read_to_string(&path)
        .map_err(|error| Report(format!("cannot read {KNOWN_DEVIATIONS}: {error}")))
}

fn deviation_named_by(reason: &str) -> Option<String> {
    let (title, _) = reason.strip_prefix(DEVIATION_REASON)?.split_once(':')?;
    Some(title.to_lowercase())
}

fn dependency_breaks(source: &Source) -> Vec<Break> {
    let mut breaks = Vec::new();
    for file in &source.files {
        let Some(from) = file.top_module().filter(|module| *module != APP) else {
            continue;
        };
        let Some(allowed) = allowed_dependencies(from) else {
            breaks.push(Break::new(
                file,
                1,
                from,
                format!("`{from}` has no row in DEPENDENCIES"),
            ));
            continue;
        };
        for (line, target) in file.crate_references() {
            let Some(to) = target
                .first()
                .filter(|to| *to != from && !USED_BY_EVERY_MODULE.contains(&to.as_str()))
            else {
                continue;
            };
            if !allowed.iter().any(|edge| edge.allows(&file.path, to)) {
                breaks.push(Break::new(
                    file,
                    line,
                    to,
                    format!("`{from}` imports `crate::{}`", target.join("::")),
                ));
            }
        }
    }
    breaks
}

fn allowed_dependencies(module: &str) -> Option<&'static [Dependency]> {
    DEPENDENCIES
        .iter()
        .find(|(name, _)| *name == module)
        .map(|(_, allowed)| *allowed)
}

fn adapter_breaks(source: &Source) -> Vec<Break> {
    let ports = source.port_domains();
    let mut breaks = Vec::new();
    for file in source.files.iter().filter(|file| is_adapter(file)) {
        let implemented = served_domains(file, &ports);
        for (line, target) in file.crate_references() {
            let Some((domain, name)) = port_named_by(target, &ports) else {
                continue;
            };
            if !implemented.contains(domain) {
                breaks.push(Break::new(file,
                    line,
                    name,
                    format!(
                        "this adapter implements ports of {implemented:?} but names `{domain}::{name}`"
                    ),
                ));
            }
        }
    }
    breaks
}

fn port_named_by<'a>(
    target: &'a [String],
    ports: &'a BTreeMap<String, String>,
) -> Option<(&'a str, &'a str)> {
    let name = target.last()?;
    let domain = ports.get(name)?;
    (target.first() == Some(domain)).then_some((domain.as_str(), name.as_str()))
}

fn actor_ref_breaks(source: &Source) -> Vec<Break> {
    source
        .files
        .iter()
        .filter(|file| file.top_module() != Some(APP))
        .flat_map(|file| {
            file.actor_refs
                .iter()
                .filter(|actor_ref| !file.refers_to_itself(&actor_ref.actor))
                .map(move |actor_ref| {
                    Break::new(
                        file,
                        actor_ref.line,
                        &actor_ref.actor,
                        format!("`ActorRef<{}>` outside `app`", actor_ref.actor),
                    )
                })
        })
        .collect()
}

fn query_breaks(source: &Source) -> Vec<Break> {
    source
        .files
        .iter()
        .filter(|file| !may_query(file))
        .flat_map(|file| {
            file.outside_references().filter_map(move |(line, target)| {
                let query = sqlx_query(target)?;
                Some(Break::new(
                    file,
                    line,
                    query,
                    format!("`sqlx::{query}` outside a Postgres adapter"),
                ))
            })
        })
        .collect()
}

fn sqlx_query(target: &[String]) -> Option<&str> {
    match target {
        [sqlx, query, ..] if sqlx == "sqlx" && query.starts_with("query") => Some(query),
        _ => None,
    }
}

fn test_module_breaks(source: &Source) -> Vec<Break> {
    let mut breaks = Vec::new();
    for file in &source.files {
        for module in &file.test_modules {
            if let Some(detail) = misplaced_test_module(file, module, source) {
                breaks.push(Break::new(file, module.line, "tests", detail));
            }
        }
    }
    for test_file in &source.test_files {
        if !source.declares_tests_of(test_file) {
            breaks.push(Break {
                file: test_file.clone(),
                line: 1,
                names: "tests".to_owned(),
                detail: "no `#[cfg(test)] mod tests;` declares this file".to_owned(),
            });
        }
    }
    breaks
}

fn misplaced_test_module(
    file: &SourceFile,
    module: &TestModule,
    source: &Source,
) -> Option<String> {
    if module.inline {
        return Some("an inline `mod tests { ... }` block".to_owned());
    }
    if !module.cfg_test {
        return Some("`mod tests;` without `#[cfg(test)]`".to_owned());
    }
    let expected = file.tests_path();
    (!source.test_files.contains(&expected)).then(|| format!("`{expected}` does not exist"))
}

fn comment_breaks(source: &Source) -> Vec<Break> {
    let mut breaks = Vec::new();
    for file in &source.files {
        for comment in file
            .comments
            .iter()
            .filter(|comment| !links_a_constant(comment))
        {
            breaks.push(Break::new(
                file,
                comment.line,
                comment.lines.first().map_or("", String::as_str),
                "a comment that is not a link above a constant".to_owned(),
            ));
        }
        for doc in file.docs.iter().filter(|doc| !doc.has_doc_test) {
            breaks.push(Break::new(
                file,
                doc.line,
                &doc.first_line,
                "a doc comment without a doc test".to_owned(),
            ));
        }
    }
    breaks
}

fn banned_name_breaks(source: &Source) -> Vec<Break> {
    let jargon = source.files.iter().flat_map(|file| {
        file.names.iter().filter_map(move |(line, name)| {
            let word = banned_word_in(name)?;
            let described = DIRECT_DESCRIPTIONS
                .iter()
                .any(|description| description.names(file, name));
            (!described).then(|| {
                Break::new(
                    file,
                    *line,
                    name,
                    format!("`{name}` contains the word `{word}`"),
                )
            })
        })
    });
    jargon.chain(stale_direct_descriptions(source)).collect()
}

fn stale_direct_descriptions(source: &Source) -> impl Iterator<Item = Break> {
    DIRECT_DESCRIPTIONS
        .iter()
        .filter(|description| {
            !source.files.iter().any(|file| {
                file.names.iter().any(|(_, name)| {
                    description.names(file, name) && banned_word_in(name).is_some()
                })
            })
        })
        .map(|description| Break {
            file: description.file.to_owned(),
            line: 1,
            names: description.name.to_owned(),
            detail: format!(
                "`{}` ({}) is in DIRECT_DESCRIPTIONS, but no longer names anything here; remove it",
                description.name, description.reason
            ),
        })
}

fn banned_word_in(name: &str) -> Option<&'static str> {
    let words = words_of(name);
    BANNED_WORDS
        .iter()
        .copied()
        .find(|banned| words.contains(&banned.to_lowercase()))
}

fn words_of(name: &str) -> Vec<String> {
    name.trim_start_matches("r#")
        .split('_')
        .flat_map(camel_case_words)
        .map(str::to_lowercase)
        .collect()
}

fn camel_case_words(part: &str) -> Vec<&str> {
    let characters: Vec<(usize, char)> = part.char_indices().collect();
    let mut starts = vec![0];
    for window in characters.windows(3) {
        if let [(_, before), (index, current), (_, after)] = *window
            && current.is_uppercase()
            && (!before.is_uppercase() || after.is_lowercase())
        {
            starts.push(index);
        }
    }
    if let [.., (_, before), (index, last)] = *characters
        && last.is_uppercase()
        && !before.is_uppercase()
    {
        starts.push(index);
    }
    starts.push(part.len());
    starts
        .windows(2)
        .filter_map(|bounds| match *bounds {
            [start, end] => part.get(start..end),
            _ => None,
        })
        .filter(|word| !word.is_empty())
        .collect()
}

fn heltour_league_breaks(source: &Source) -> Vec<Break> {
    source
        .files
        .iter()
        .filter(|file| !matches!(file.top_module(), Some(APP | HELTOUR)))
        .filter(|file| !TALK_TO_HELTOUR_ABOUT_A_LEAGUE.contains(&file.path.as_str()))
        .flat_map(|file| {
            file.crate_references().filter_map(move |(line, target)| {
                let name = heltour_league_type(target)?;
                Some(Break::new(
                    file,
                    line,
                    name,
                    format!("names `crate::{}`", target.join("::")),
                ))
            })
        })
        .collect()
}

fn heltour_league_type(target: &[String]) -> Option<&str> {
    HELTOUR_LEAGUE_TYPES
        .iter()
        .find(|league_type| {
            target
                .iter()
                .map(String::as_str)
                .eq(league_type.iter().copied())
        })
        .and_then(|league_type| league_type.last().copied())
}

fn check(rule: Rule, find: fn(&Source) -> Vec<Break>) -> Result<(), Report> {
    let source = SOURCE.as_ref().map_err(Clone::clone)?;
    let breaks = find(source);
    let excuses = excuses_for(rule);
    let mut report = String::new();
    let unexcused: Vec<&Break> = breaks
        .iter()
        .filter(|found| !excuses.iter().any(|excuse| excuse.covers(found)))
        .collect();
    for found in &unexcused {
        let _ = writeln!(report, "{}:{}: {}", found.file, found.line, found.detail);
    }
    if !unexcused.is_empty() {
        let _ = writeln!(
            report,
            "  rule: {}\n  guide: {}\n  A break that must stay goes in DEVIATIONS and in {KNOWN_DEVIATIONS}.",
            rule.statement(),
            rule.guide(),
        );
    }
    for excuse in excuses
        .iter()
        .filter(|excuse| !breaks.iter().any(|found| excuse.covers(found)))
    {
        let _ = writeln!(
            report,
            "{}: `{}` is allow-listed, but no longer breaks the rule that {} ({}).\n  \
             Remove it from DEVIATIONS, and from **{}** in {KNOWN_DEVIATIONS}.",
            excuse.file,
            excuse.names,
            rule.statement(),
            rule.guide(),
            excuse.listed_as,
        );
    }
    Report::unless_empty(report)
}

#[derive(Clone)]
struct Report(String);

impl Report {
    fn unless_empty(report: String) -> Result<(), Self> {
        if report.is_empty() {
            Ok(())
        } else {
            Err(Self(report))
        }
    }
}

impl fmt::Debug for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "\n{}", self.0)
    }
}

fn is_within(file: &str, module: &str) -> bool {
    file.strip_suffix(".rs") == Some(module)
        || file
            .strip_prefix(module)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn is_adapter(file: &SourceFile) -> bool {
    POSTGRES_ADAPTERS
        .iter()
        .chain(HTTP_ADAPTERS)
        .any(|adapter| is_within(&file.path, adapter))
}

fn may_query(file: &SourceFile) -> bool {
    POSTGRES_ADAPTERS
        .iter()
        .chain(QUERIES_BESIDE_POSTGRES_ADAPTERS)
        .any(|allowed| is_within(&file.path, allowed))
}

fn served_domains(file: &SourceFile, ports: &BTreeMap<String, String>) -> BTreeSet<String> {
    let mut domains: BTreeSet<String> = file
        .implemented_traits
        .iter()
        .filter_map(|target| match target {
            Target::InCrate(path) => port_named_by(path, ports).map(|(domain, _)| domain),
            Target::Outside(path) => match path.as_slice() {
                [name] if file.public_traits.contains(name) => file.top_module(),
                _ => None,
            },
        })
        .map(str::to_owned)
        .collect();
    if domains.is_empty() {
        domains.extend(file.top_module().map(str::to_owned));
    }
    domains
}

fn links_a_constant(comment: &Comment) -> bool {
    let is_link = |line: &String| line.starts_with("// https://") || line.starts_with("// http://");
    let above_constant = ["const ", "pub const ", "pub(crate) const "]
        .iter()
        .any(|start| comment.next_line.starts_with(start));
    let described_link = match comment.lines.as_slice() {
        [link] => is_link(link),
        [description, link] => description.starts_with("// ") && is_link(link),
        _ => false,
    };
    comment.on_own_lines && above_constant && described_link
}
