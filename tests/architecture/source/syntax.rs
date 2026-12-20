use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::visit::{self, Visit};

use super::{ActorRefUse, Expectation, Target, TestModule};

#[derive(Debug, Default)]
pub struct Syntax {
    pub references: Vec<(usize, Target)>,
    pub public_traits: Vec<String>,
    pub implemented_traits: Vec<Target>,
    pub local_types: BTreeSet<String>,
    pub actor_refs: Vec<ActorRefUse>,
    pub test_modules: Vec<TestModule>,
    pub names: Vec<(usize, String)>,
    pub expectations: Vec<Expectation>,
}

pub fn read(module: &[String], file: &syn::File) -> Syntax {
    let mut declarations = Declarations::default();
    declarations.visit_file(file);
    let mut collector = Collector {
        module,
        aliases: BTreeMap::new(),
        child_modules: declarations.child_modules,
        syntax: Syntax {
            local_types: declarations.local_types,
            ..Syntax::default()
        },
    };
    for tree in &declarations.uses {
        collector.import(&[], tree);
    }
    collector.syntax.references.clear();
    collector.syntax.names.clear();
    collector.visit_file(file);
    collector.syntax
}

struct Collector<'a> {
    module: &'a [String],
    aliases: BTreeMap<String, Target>,
    child_modules: BTreeSet<String>,
    syntax: Syntax,
}

impl Collector<'_> {
    fn resolve(&self, path: &[String]) -> Target {
        let Some((head, rest)) = path.split_first() else {
            return Target::Outside(Vec::new());
        };
        let base = match head.as_str() {
            "crate" => Target::InCrate(Vec::new()),
            "self" => Target::InCrate(self.module.to_vec()),
            "super" => Target::InCrate(parent_of(self.module)),
            _ => {
                if let Some(alias) = self.aliases.get(head) {
                    alias.clone()
                } else if self.child_modules.contains(head) {
                    Target::InCrate([self.module, std::slice::from_ref(head)].concat())
                } else {
                    return Target::Outside(path.to_vec());
                }
            }
        };
        rest.iter().fold(base, |target, segment| match target {
            Target::InCrate(path) if segment == "super" => Target::InCrate(parent_of(&path)),
            Target::InCrate(path) => Target::InCrate([path, vec![segment.clone()]].concat()),
            Target::Outside(path) => Target::Outside([path, vec![segment.clone()]].concat()),
        })
    }

    fn refer(&mut self, line: usize, path: &[String]) {
        let target = self.resolve(path);
        self.syntax.references.push((line, target));
    }

    fn import(&mut self, prefix: &[String], tree: &syn::UseTree) {
        match tree {
            syn::UseTree::Path(path) => {
                self.import(&[prefix, &[path.ident.to_string()]].concat(), &path.tree);
            }
            syn::UseTree::Name(name) if name.ident == "self" => {
                if let Some(last) = prefix.last() {
                    self.alias(line_of(name.ident.span()), last.clone(), prefix);
                }
            }
            syn::UseTree::Name(name) => {
                let full = [prefix, &[name.ident.to_string()]].concat();
                self.alias(line_of(name.ident.span()), name.ident.to_string(), &full);
            }
            syn::UseTree::Rename(rename) => {
                let full = [prefix, &[rename.ident.to_string()]].concat();
                self.name(&rename.rename);
                self.alias(
                    line_of(rename.ident.span()),
                    rename.rename.to_string(),
                    &full,
                );
            }
            syn::UseTree::Glob(glob) => self.refer(line_of(glob.star_token.span), prefix),
            syn::UseTree::Group(group) => {
                for tree in &group.items {
                    self.import(prefix, tree);
                }
            }
        }
    }

    fn alias(&mut self, line: usize, name: String, path: &[String]) {
        let target = self.resolve(path);
        self.syntax.references.push((line, target.clone()));
        self.aliases.insert(name, target);
    }

    fn name(&mut self, ident: &syn::Ident) {
        self.syntax
            .names
            .push((line_of(ident.span()), ident.to_string()));
    }

    fn note_actor_refs(&mut self, path: &syn::Path) {
        for segment in &path.segments {
            if segment.ident != "ActorRef" && segment.ident != "WeakActorRef" {
                continue;
            }
            let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
                continue;
            };
            let actor = arguments.args.iter().find_map(|argument| match argument {
                syn::GenericArgument::Type(syn::Type::Path(actor)) => actor
                    .path
                    .segments
                    .last()
                    .map(|last| last.ident.to_string()),
                _ => None,
            });
            self.syntax.actor_refs.push(ActorRefUse {
                line: line_of(segment.ident.span()),
                actor: actor.unwrap_or_default(),
            });
        }
    }

    fn refer_to_macro_paths(&mut self, tokens: TokenStream) {
        let trees: Vec<TokenTree> = tokens.into_iter().collect();
        let mut rest = trees.as_slice();
        while let Some((first, tail)) = rest.split_first() {
            rest = tail;
            match first {
                TokenTree::Group(group) => self.refer_to_macro_paths(group.stream()),
                TokenTree::Ident(ident) => {
                    let mut path = vec![ident.to_string()];
                    while let [
                        TokenTree::Punct(colon),
                        TokenTree::Punct(other),
                        TokenTree::Ident(next),
                        after @ ..,
                    ] = rest
                        && colon.as_char() == ':'
                        && other.as_char() == ':'
                    {
                        path.push(next.to_string());
                        rest = after;
                    }
                    if path.len() > 1 {
                        self.refer(line_of(ident.span()), &path);
                    }
                }
                TokenTree::Punct(_) | TokenTree::Literal(_) => {}
            }
        }
    }
}

fn parent_of(module: &[String]) -> Vec<String> {
    module
        .split_last()
        .map_or_else(Vec::new, |(_, parent)| parent.to_vec())
}

fn line_of(span: Span) -> usize {
    span.start().line
}

fn segments_of(path: &syn::Path) -> Vec<String> {
    path.segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect()
}

fn reason_of(attribute: &syn::Attribute) -> Option<String> {
    let mut reason = None;
    attribute
        .parse_nested_meta(|meta| {
            if meta.path.is_ident("reason") {
                let value: syn::LitStr = meta.value()?.parse()?;
                reason = Some(value.value());
            }
            Ok(())
        })
        .ok()?;
    reason
}

fn is_cfg_test(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && matches!(&attribute.meta, syn::Meta::List(list) if list.tokens.to_string() == "test")
    })
}

fn attributes_of(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Const(item) => &item.attrs,
        syn::Item::Enum(item) => &item.attrs,
        syn::Item::Fn(item) => &item.attrs,
        syn::Item::Impl(item) => &item.attrs,
        syn::Item::Macro(item) => &item.attrs,
        syn::Item::Mod(item) => &item.attrs,
        syn::Item::Static(item) => &item.attrs,
        syn::Item::Struct(item) => &item.attrs,
        syn::Item::Trait(item) => &item.attrs,
        syn::Item::Type(item) => &item.attrs,
        syn::Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

#[derive(Default)]
struct Declarations {
    uses: Vec<syn::UseTree>,
    child_modules: BTreeSet<String>,
    local_types: BTreeSet<String>,
}

impl<'ast> Visit<'ast> for Declarations {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        if !is_cfg_test(attributes_of(item)) {
            visit::visit_item(self, item);
        }
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.uses.push(item.tree.clone());
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        self.child_modules.insert(item.ident.to_string());
        visit::visit_item_mod(self, item);
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        self.local_types.insert(item.ident.to_string());
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        self.local_types.insert(item.ident.to_string());
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        let cfg_test = is_cfg_test(attributes_of(item));
        if let syn::Item::Mod(module) = item
            && module.ident == "tests"
        {
            self.syntax.test_modules.push(TestModule {
                line: line_of(module.ident.span()),
                inline: module.content.is_some(),
                cfg_test,
            });
        }
        if !cfg_test {
            visit::visit_item(self, item);
        }
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.import(&[], &item.tree);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        if let Some(first) = path.segments.first() {
            self.refer(line_of(first.ident.span()), &segments_of(path));
        }
        self.note_actor_refs(path);
        visit::visit_path(self, path);
    }

    fn visit_attribute(&mut self, attribute: &'ast syn::Attribute) {
        if attribute.path().is_ident("expect")
            && let Some(reason) = reason_of(attribute)
        {
            self.syntax.expectations.push(Expectation {
                line: line_of(attribute.pound_token.span),
                reason,
            });
        }
        visit::visit_attribute(self, attribute);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.refer_to_macro_paths(mac.tokens.clone());
        visit::visit_macro(self, mac);
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        if matches!(item.vis, syn::Visibility::Public(_)) {
            self.syntax.public_traits.push(item.ident.to_string());
        }
        self.name(&item.ident);
        visit::visit_item_trait(self, item);
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        if let Some((path, _)) = &item.trait_ {
            let target = self.resolve(&segments_of(path));
            self.syntax.implemented_traits.push(target);
        }
        visit::visit_item_impl(self, item);
    }

    fn visit_signature(&mut self, signature: &'ast syn::Signature) {
        self.name(&signature.ident);
        visit::visit_signature(self, signature);
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        self.name(&item.ident);
        visit::visit_item_struct(self, item);
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        self.name(&item.ident);
        visit::visit_item_enum(self, item);
    }

    fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
        self.name(&item.ident);
        visit::visit_item_type(self, item);
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.name(&item.ident);
        visit::visit_item_const(self, item);
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        self.name(&item.ident);
        visit::visit_item_static(self, item);
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        self.name(&item.ident);
        visit::visit_item_mod(self, item);
    }

    fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
        if let Some(ident) = &item.ident {
            self.name(ident);
        }
        visit::visit_item_macro(self, item);
    }

    fn visit_variant(&mut self, variant: &'ast syn::Variant) {
        self.name(&variant.ident);
        visit::visit_variant(self, variant);
    }

    fn visit_field(&mut self, field: &'ast syn::Field) {
        if let Some(ident) = &field.ident {
            self.name(ident);
        }
        visit::visit_field(self, field);
    }

    fn visit_pat_ident(&mut self, pattern: &'ast syn::PatIdent) {
        self.name(&pattern.ident);
        visit::visit_pat_ident(self, pattern);
    }

    fn visit_type_param(&mut self, parameter: &'ast syn::TypeParam) {
        self.name(&parameter.ident);
        visit::visit_type_param(self, parameter);
    }

    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.name(&item.ident);
        visit::visit_impl_item_const(self, item);
    }

    fn visit_impl_item_type(&mut self, item: &'ast syn::ImplItemType) {
        self.name(&item.ident);
        visit::visit_impl_item_type(self, item);
    }

    fn visit_trait_item_const(&mut self, item: &'ast syn::TraitItemConst) {
        self.name(&item.ident);
        visit::visit_trait_item_const(self, item);
    }

    fn visit_trait_item_type(&mut self, item: &'ast syn::TraitItemType) {
        self.name(&item.ident);
        visit::visit_trait_item_type(self, item);
    }
}
