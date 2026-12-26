//! Source rules: what a generated module may contain.
//!
//! This is a guard against accidents, not a sandbox. It allows a short list of
//! `std` modules and macros and rejects everything else, so a new way to reach the
//! outside world is rejected by default. It does not limit memory use.

use proc_macro2::{TokenStream, TokenTree};
use std::collections::BTreeSet;
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Ident, Item, Pat, Token, UseTree};

pub(crate) const STD_MODULES: &[&str] = &[
    "array",
    "ascii",
    "borrow",
    "char",
    "cmp",
    "collections",
    "convert",
    "default",
    "f64",
    "fmt",
    "hash",
    "i64",
    "iter",
    "marker",
    "mem",
    "num",
    "ops",
    "option",
    "result",
    "slice",
    "str",
    "string",
    "vec",
];

const PRIMITIVES: &[&str] = &[
    "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "str", "u8", "u16",
    "u32", "u64", "u128", "usize",
];

pub(crate) const MACROS: &[&str] = &[
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "format",
    "matches",
    "panic",
    "unreachable",
    "vec",
    "write",
    "writeln",
];

const ATTRIBUTES: &[&str] = &["derive", "doc", "inline", "must_use"];

/// Returns `(line in the module, message)` for every broken rule.
pub(crate) fn check(code: &str, function: &str) -> Vec<(usize, String)> {
    let file = match syn::parse_file(code) {
        Ok(file) => file,
        Err(e) => return vec![(e.span().start().line, format!("syntax error: {e}"))],
    };
    let mut rules = Rules::default();
    match code.parse() {
        Ok(tokens) => rules.reject_unsafe(tokens),
        Err(e) => return vec![(1, format!("syntax error: {e}"))],
    }
    let mut imports = Imports(&mut rules.known);
    imports.visit_file(&file);
    rules.visit_file(&file);
    let defined = file.items.iter().any(|i| {
        matches!(i, Item::Fn(f)
            if f.sig.ident == function && matches!(f.vis, syn::Visibility::Public(_)))
    });
    if !defined {
        rules
            .broken
            .push((1, format!("the module must define `pub fn {function}`")));
    }
    rules.broken
}

/// Collects names that `use` brings into scope and types defined in the module.
struct Imports<'a>(&'a mut BTreeSet<String>);

impl<'ast> Visit<'ast> for Imports<'_> {
    fn visit_use_name(&mut self, n: &'ast syn::UseName) {
        self.0.insert(name(&n.ident));
    }

    fn visit_use_rename(&mut self, n: &'ast syn::UseRename) {
        self.0.insert(name(&n.rename));
    }

    fn visit_item_enum(&mut self, n: &'ast syn::ItemEnum) {
        self.0.insert(name(&n.ident));
    }
}

#[derive(Default)]
struct Rules {
    known: BTreeSet<String>,
    broken: Vec<(usize, String)>,
}

/// The identifier without a raw `r#` prefix.
fn name(ident: &Ident) -> String {
    ident.unraw().to_string()
}

fn is_std(root: &str) -> bool {
    matches!(root, "std" | "core" | "alloc")
}

impl Rules {
    fn reject(&mut self, at: &impl Spanned, message: impl Into<String>) {
        self.broken.push((at.span().start().line, message.into()));
    }

    /// Looks at the tokens, because `unsafe` can be in blocks, functions, impls,
    /// traits, function types and macro arguments.
    fn reject_unsafe(&mut self, tokens: TokenStream) {
        for token in tokens {
            match token {
                TokenTree::Group(g) => self.reject_unsafe(g.stream()),
                TokenTree::Ident(i) if i == "unsafe" => self.reject(&i, "`unsafe` is not allowed"),
                _ => {}
            }
        }
    }

    fn std_module(&mut self, module: &Ident) {
        let m = name(module);
        if !STD_MODULES.contains(&m.as_str()) {
            self.reject(module, format!("`std::{m}` is not allowed"));
        }
    }

    /// Checks the part of a `use` that follows `std::`.
    fn std_use(&mut self, tree: &UseTree) {
        match tree {
            UseTree::Path(p) => self.std_module(&p.ident),
            UseTree::Name(n) => self.std_module(&n.ident),
            UseTree::Rename(r) => self.std_module(&r.ident),
            UseTree::Group(g) => g.items.iter().for_each(|t| self.std_use(t)),
            UseTree::Glob(g) => self.reject(g, "`use std::*` is not allowed"),
        }
    }

    fn use_root(&mut self, tree: &UseTree) {
        let root = match tree {
            UseTree::Path(p) if is_std(&name(&p.ident)) => return self.std_use(&p.tree),
            UseTree::Group(g) => return g.items.iter().for_each(|t| self.use_root(t)),
            UseTree::Path(p) => &p.ident,
            UseTree::Name(n) => &n.ident,
            UseTree::Rename(r) => &r.ident,
            UseTree::Glob(g) => return self.reject(g, "this glob import is not allowed"),
        };
        let r = name(root);
        // `use Token::*` for an enum in this module is fine; `use std as s` is not.
        let local = matches!(tree, UseTree::Path(_)) && self.known.contains(&r);
        if !local {
            self.reject(root, format!("importing from `{r}` is not allowed"));
        }
    }

    /// Checks the arguments of an allowed macro, which syn leaves as raw tokens.
    fn macro_arguments(&mut self, mac: &syn::Macro, which: &str) {
        let list = Punctuated::<Expr, Token![,]>::parse_terminated;
        let tokens = mac.tokens.clone();
        let exprs: Option<Vec<Expr>> = match which {
            "matches" => {
                let parser = |input: ParseStream| {
                    let subject: Expr = input.parse()?;
                    input.parse::<Token![,]>()?;
                    let pattern = Pat::parse_multi_with_leading_vert(input)?;
                    let guard = match input.parse::<Option<Token![if]>>()? {
                        Some(_) => Some(input.parse::<Expr>()?),
                        None => None,
                    };
                    input.parse::<Option<Token![,]>>()?;
                    Ok((subject, pattern, guard))
                };
                parser.parse2(tokens).ok().map(|(subject, pattern, guard)| {
                    self.visit_pat(&pattern);
                    std::iter::once(subject).chain(guard).collect()
                })
            }
            _ => list
                .parse2(tokens.clone())
                .ok()
                .map(|p| p.into_iter().collect())
                .or_else(|| {
                    let repeat = |input: ParseStream| {
                        let item: Expr = input.parse()?;
                        input.parse::<Token![;]>()?;
                        Ok(vec![item, input.parse()?])
                    };
                    repeat.parse2(tokens).ok()
                }),
        };
        match exprs {
            Some(exprs) => exprs.iter().for_each(|e| self.visit_expr(e)),
            None => self.reject(mac, format!("cannot read the arguments of `{which}!`")),
        }
    }
}

impl<'ast> Visit<'ast> for Rules {
    fn visit_item(&mut self, item: &'ast Item) {
        match item {
            Item::Const(_)
            | Item::Enum(_)
            | Item::Fn(_)
            | Item::Impl(_)
            | Item::Struct(_)
            | Item::Type(_)
            | Item::Use(_) => {}
            Item::Macro(m) if m.ident.is_some() => {
                self.reject(item, "`macro_rules!` is not allowed");
                return;
            }
            Item::Macro(_) => {}
            other => {
                self.reject(
                    other,
                    "only functions, constants, types, impls and imports are allowed",
                );
                return;
            }
        }
        visit::visit_item(self, item);
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.use_root(&item.tree);
        item.attrs.iter().for_each(|a| self.visit_attribute(a));
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut segments = path.segments.iter();
        let (first, second) = (segments.next(), segments.next());
        if let (Some(first), Some(second)) = (first, second) {
            let root = name(&first.ident);
            let lowercase = root.starts_with(|c: char| c.is_lowercase());
            if is_std(&root) {
                self.std_module(&second.ident);
            } else if path.leading_colon.is_some()
                || (lowercase
                    && !PRIMITIVES.contains(&root.as_str())
                    && !self.known.contains(&root))
            {
                self.reject(path, format!("paths into `{root}` are not allowed"));
            }
        }
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let which = mac.path.get_ident().map(name).unwrap_or_default();
        if MACROS.contains(&which.as_str()) {
            self.macro_arguments(mac, &which);
        } else {
            let last = mac.path.segments.last().map(|s| name(&s.ident));
            let shown = last.unwrap_or_default();
            self.reject(mac, format!("the macro `{shown}!` is not allowed"));
        }
    }

    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        let which = attr.path().get_ident().map(name).unwrap_or_default();
        if !ATTRIBUTES.contains(&which.as_str()) {
            self.reject(
                attr,
                "only doc, derive, inline and must_use attributes are allowed",
            );
        }
        // `#[doc = include_str!(...)]` would read a file.
        if let syn::Meta::NameValue(nv) = &attr.meta {
            if !matches!(&nv.value, Expr::Lit(_)) {
                self.reject(attr, "an attribute value must be a literal");
            }
        }
    }
}
