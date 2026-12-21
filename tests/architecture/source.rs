mod comments;
mod syntax;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::str::FromStr;

use proc_macro2::TokenStream;

pub use comments::{Comment, Doc};

#[derive(Debug)]
pub struct Source {
    pub files: Vec<SourceFile>,
    pub test_files: BTreeSet<String>,
}

#[derive(Debug)]
pub struct SourceFile {
    pub path: String,
    pub module: Vec<String>,
    pub references: Vec<(usize, Target)>,
    pub public_traits: Vec<String>,
    pub implemented_traits: Vec<Target>,
    pub local_types: BTreeSet<String>,
    pub actor_refs: Vec<ActorRefUse>,
    pub test_modules: Vec<TestModule>,
    pub names: Vec<(usize, String)>,
    pub comments: Vec<Comment>,
    pub docs: Vec<Doc>,
    pub expectations: Vec<Expectation>,
}

#[derive(Debug, Clone)]
pub enum Target {
    InCrate(Vec<String>),
    Outside(Vec<String>),
}

#[derive(Debug)]
pub struct ActorRefUse {
    pub line: usize,
    pub actor: String,
}

#[derive(Debug)]
pub struct Expectation {
    pub line: usize,
    pub reason: String,
}

#[derive(Debug)]
pub struct TestModule {
    pub line: usize,
    pub inline: bool,
    pub cfg_test: bool,
}

impl Source {
    pub fn read() -> Result<Self, String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut paths = Vec::new();
        rust_files(&root.join("src"), root, &mut paths);
        let (test_paths, code_paths): (Vec<String>, Vec<String>) =
            paths.into_iter().partition(|path| is_test_file(path));
        Ok(Self {
            files: code_paths
                .iter()
                .map(|path| SourceFile::read(root, path))
                .collect::<Result<_, _>>()?,
            test_files: test_paths
                .into_iter()
                .filter(|path| path.ends_with("/tests.rs"))
                .collect(),
        })
    }

    pub fn port_domains(&self) -> BTreeMap<String, String> {
        self.files
            .iter()
            .flat_map(|file| {
                let domain = file.top_module().unwrap_or_default().to_owned();
                file.public_traits
                    .iter()
                    .map(move |name| (name.clone(), domain.clone()))
            })
            .collect()
    }

    pub fn declares_tests_of(&self, test_file: &str) -> bool {
        self.files.iter().any(|file| {
            file.tests_path() == test_file
                && file
                    .test_modules
                    .iter()
                    .any(|module| module.cfg_test && !module.inline)
        })
    }
}

impl SourceFile {
    fn read(root: &Path, path: &str) -> Result<Self, String> {
        let text = fs::read_to_string(root.join(path))
            .map_err(|error| format!("cannot read {path}: {error}"))?;
        let tokens = TokenStream::from_str(&text)
            .map_err(|error| format!("cannot tokenize {path}: {error}"))?;
        let file: syn::File =
            syn::parse2(tokens.clone()).map_err(|error| format!("cannot parse {path}: {error}"))?;
        let module = module_of(path);
        let syntax = syntax::read(&module, &file);
        let (comments, docs) = comments::read(&text, tokens);
        Ok(Self {
            path: path.to_owned(),
            module,
            references: syntax.references,
            public_traits: syntax.public_traits,
            implemented_traits: syntax.implemented_traits,
            local_types: syntax.local_types,
            actor_refs: syntax.actor_refs,
            test_modules: syntax.test_modules,
            names: syntax.names,
            expectations: syntax.expectations,
            comments,
            docs,
        })
    }

    pub fn top_module(&self) -> Option<&str> {
        self.module.first().map(String::as_str)
    }

    pub fn crate_references(&self) -> impl Iterator<Item = (usize, &[String])> {
        self.references
            .iter()
            .filter_map(|(line, target)| match target {
                Target::InCrate(path) => Some((*line, path.as_slice())),
                Target::Outside(_) => None,
            })
    }

    pub fn outside_references(&self) -> impl Iterator<Item = (usize, &[String])> {
        self.references
            .iter()
            .filter_map(|(line, target)| match target {
                Target::Outside(path) => Some((*line, path.as_slice())),
                Target::InCrate(_) => None,
            })
    }

    pub fn refers_to_itself(&self, actor: &str) -> bool {
        actor == "Self" || self.local_types.contains(actor)
    }

    pub fn tests_path(&self) -> String {
        match self.path.as_str() {
            "src/lib.rs" | "src/main.rs" => "src/tests.rs".to_owned(),
            path => format!("{}/tests.rs", path.trim_end_matches(".rs")),
        }
    }
}

fn rust_files(directory: &Path, root: &Path, paths: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, root, paths);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && let Ok(relative) = path.strip_prefix(root)
        {
            paths.push(relative.to_string_lossy().into_owned());
        }
    }
}

fn is_test_file(path: &str) -> bool {
    path == "src/testing.rs" || path.ends_with("/tests.rs") || path.contains("/tests/")
}

fn module_of(path: &str) -> Vec<String> {
    let inner = path
        .strip_prefix("src/")
        .unwrap_or(path)
        .trim_end_matches(".rs");
    if matches!(inner, "lib" | "main") {
        return Vec::new();
    }
    inner.split('/').map(str::to_owned).collect()
}
