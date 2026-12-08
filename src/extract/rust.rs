//! Rust: free functions, methods in `impl` blocks, trait default methods, nested `fn`s.
//!
//! Qualified names follow the language's own spelling: `Config::new` for inherent
//! methods, `<Config as Display>::fmt` for trait implementations (so two `fmt`s in one
//! file stay distinct), `outer::inner` for nested functions, `a::b::c` for modules.

use tree_sitter::Node;

use super::Language;
use super::walker::{FunctionNode, LanguageExtractor, NodeRole, collapse_whitespace, node_text};

/// How deep [`type_label`] follows nested type syntax before giving up and quoting the
/// source text. Real code stays far below this; adversarial code must not recurse forever.
const MAX_TYPE_DEPTH: u32 = 8;

/// Reads Rust source.
#[derive(Debug, Clone, Copy, Default)]
pub struct RustExtractor;

impl LanguageExtractor for RustExtractor {
    fn language(&self) -> Language {
        Language::Rust
    }

    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_rust::LANGUAGE.into()
    }

    fn separator(&self) -> &'static str {
        "::"
    }

    fn function_kinds(&self) -> &'static [&'static str] {
        &["function_item"]
    }

    fn classify<'tree>(&self, node: Node<'tree>, kind: &str, source: &[u8]) -> NodeRole<'tree> {
        match kind {
            "function_item" => function(node, source).map_or(NodeRole::Other, NodeRole::Function),
            "impl_item" => impl_label(node, source).map_or(NodeRole::Other, NodeRole::Scope),
            // Only inline modules and traits with a body can contain functions.
            "mod_item" | "trait_item" if node.child_by_field_name("body").is_some() => {
                named_scope(node, source)
            }
            // Items that can never contain a function worth tracking: prune them.
            "use_declaration"
            | "struct_item"
            | "enum_item"
            | "union_item"
            | "type_item"
            | "const_item"
            | "static_item"
            | "attribute_item"
            | "inner_attribute_item"
            | "macro_definition"
            | "macro_invocation"
            | "extern_crate_declaration"
            | "line_comment"
            | "block_comment" => NodeRole::Skip,
            _ => NodeRole::Other,
        }
    }
}

fn function<'tree>(node: Node<'tree>, source: &[u8]) -> Option<FunctionNode<'tree>> {
    let name = node
        .child_by_field_name("name")
        .filter(|n| !n.is_missing())?;
    Some(FunctionNode {
        name: node_text(name, source),
        qualifier: None,
        body: node.child_by_field_name("body")?,
    })
}

fn named_scope<'tree>(node: Node<'tree>, source: &[u8]) -> NodeRole<'tree> {
    node.child_by_field_name("name")
        .filter(|name| !name.is_missing())
        .map_or(NodeRole::Other, |name| {
            NodeRole::Scope(node_text(name, source))
        })
}

/// `Config` for `impl Config`, `<Config as Display>` for `impl Display for Config`.
fn impl_label(node: Node<'_>, source: &[u8]) -> Option<String> {
    let implementing = type_label(node.child_by_field_name("type")?, source, MAX_TYPE_DEPTH);
    Some(match node.child_by_field_name("trait") {
        Some(implemented) => {
            let implemented = type_label(implemented, source, MAX_TYPE_DEPTH);
            format!("<{implementing} as {implemented}>")
        }
        None => implementing,
    })
}

/// The name of a type without generic arguments or module path:
/// `std::fmt::Display` → `Display`, `Stack<T>` → `Stack`, `&Foo` → `&Foo`.
fn type_label(node: Node<'_>, source: &[u8], depth: u32) -> String {
    let inner = |field: &str| {
        node.child_by_field_name(field)
            .filter(|_| depth > 0)
            .map(|child| type_label(child, source, depth - 1))
    };
    let label = match node.kind() {
        "generic_type" => inner("type"),
        "scoped_type_identifier" | "scoped_identifier" => inner("name"),
        "reference_type" => inner("type").map(|target| format!("&{target}")),
        _ => None,
    };
    label.unwrap_or_else(|| collapse_whitespace(&node_text(node, source)))
}

#[cfg(test)]
mod tests {
    use super::super::{ParseQuality, extract};
    use super::*;

    fn parse(source: &str) -> super::super::ParsedFile {
        extract(Language::Rust, source.as_bytes()).unwrap()
    }

    fn names(source: &str) -> Vec<String> {
        parse(source)
            .functions
            .into_iter()
            .map(|f| f.qualified_name)
            .collect()
    }

    #[test]
    fn free_functions() {
        let file = parse("fn alpha() {}\n\npub fn beta(x: u32) -> u32 { x }\n");
        assert_eq!(file.quality, ParseQuality::Clean);
        let found: Vec<_> = file
            .functions
            .iter()
            .map(|f| {
                (
                    f.name.as_str(),
                    f.signature.as_str(),
                    f.lines.start,
                    f.lines.end,
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("alpha", "fn alpha()", 1, 1),
                ("beta", "pub fn beta(x: u32) -> u32", 3, 3),
            ]
        );
    }

    #[test]
    fn inherent_and_trait_methods_are_qualified_by_their_impl() {
        let source = r"
struct Config;
impl Config {
    pub fn new() -> Self { Config }
}
impl std::fmt::Display for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) }
}
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) }
}
";
        assert_eq!(
            names(source),
            [
                "Config::new",
                "<Config as Display>::fmt",
                "<Config as Debug>::fmt"
            ]
        );
    }

    #[test]
    fn generic_impls_drop_their_type_arguments() {
        let source =
            "impl<T: Clone> Stack<T> { fn push(&mut self, item: T) { self.items.push(item); } }
impl<T> From<Vec<T>> for Stack<T> { fn from(items: Vec<T>) -> Self { Stack { items } } }";
        assert_eq!(names(source), ["Stack::push", "<Stack as From>::from"]);
    }

    #[test]
    fn references_and_paths_in_impl_headers() {
        let source = "impl<'a> IntoIterator for &'a Stack { fn into_iter(self) {} }";
        assert_eq!(names(source), ["<&Stack as IntoIterator>::into_iter"]);
    }

    #[test]
    fn nested_functions_are_qualified_by_their_parent() {
        let source = "fn outer() {\n    fn inner() { let _ = 1; }\n    inner();\n}";
        assert_eq!(names(source), ["outer", "outer::inner"]);
    }

    #[test]
    fn modules_qualify_functions() {
        let source = "mod a { pub mod b { pub fn c() {} } fn d() {} }\nmod external;";
        assert_eq!(names(source), ["a::b::c", "a::d"]);
    }

    #[test]
    fn trait_default_methods_count_but_required_methods_do_not() {
        let source =
            "trait Shape { fn area(&self) -> f64; fn describe(&self) -> String { String::new() } }";
        assert_eq!(names(source), ["Shape::describe"]);
    }

    #[test]
    fn signatures_keep_generics_where_clauses_and_qualifiers() {
        let file = parse(
            "pub async unsafe fn run<T>(\n    value: T,\n) -> Result<T, Error>\nwhere\n    T: Send,\n{\n    Ok(value)\n}",
        );
        assert_eq!(
            file.functions[0].signature,
            "pub async unsafe fn run<T>( value: T, ) -> Result<T, Error> where T: Send,"
        );
        assert_eq!(file.functions[0].lines.len(), 8);
    }

    #[test]
    fn closures_extern_blocks_and_macro_bodies_are_not_functions() {
        let source = r#"
fn real() { let f = |x: u32| x + 1; f(1); }
extern "C" { fn from_c(x: u32) -> u32; }
macro_rules! make { () => { fn from_macro() {} }; }
"#;
        assert_eq!(names(source), ["real"]);
    }

    #[test]
    fn test_modules_are_just_modules() {
        let source =
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn it_works() { assert!(true); }\n}";
        assert_eq!(names(source), ["tests::it_works"]);
    }

    #[test]
    fn conditionally_compiled_twins_keep_both_entries_in_source_order() {
        let source =
            "#[cfg(unix)]\nfn sep() -> char { '/' }\n#[cfg(windows)]\nfn sep() -> char { '\\\\' }";
        let file = parse(source);
        assert_eq!(file.functions.len(), 2);
        assert_eq!(
            file.functions[0].qualified_name,
            file.functions[1].qualified_name
        );
        assert_ne!(file.functions[0].body_hash, file.functions[1].body_hash);
    }

    #[test]
    fn unicode_identifiers_survive() {
        assert_eq!(names("fn größe() {}"), ["größe"]);
    }

    #[test]
    fn syntax_errors_are_flagged_but_intact_functions_are_still_found() {
        let file = parse("fn good() { 1; }\nfn broken( {{{\nfn also_good() { 2; }");
        assert_eq!(file.quality, ParseQuality::SyntaxErrors);
        assert!(file.functions.iter().any(|f| f.name == "good"));
    }

    #[test]
    fn rust_2015_try_macro_is_a_local_error_that_hides_no_function() {
        // `try!` is a reserved word in modern Rust, so the grammar reports an error, but
        // only inside the body: both functions are still found and trusted.
        let file = parse("fn old() -> u8 { let x = try!(read()); x }\nfn fine() { 1; }");
        assert_eq!(file.quality, ParseQuality::LocalErrors);
        assert!(file.quality.is_trustworthy());
        assert_eq!(file.functions.len(), 2);
    }

    #[test]
    fn garbage_between_items_is_structural_damage() {
        let file = parse("fn a() { 1; }\n)))\nfn b() { 2; }");
        assert_eq!(file.quality, ParseQuality::SyntaxErrors);
        assert!(!file.quality.is_trustworthy());
    }

    // --- body hash normalization -------------------------------------------------

    fn hash_of(source: &str) -> super::super::BodyHash {
        parse(source).functions[0].body_hash
    }

    #[test]
    fn hash_ignores_whitespace_and_comments() {
        let compact = hash_of("fn f(a: u32) -> u32 { let b = a + 1; b * 2 }");
        let spaced = hash_of(
            "fn f(a: u32) -> u32 {\n    // add one\n    let b = a +   1; /* block */\n\n    b * 2\n}",
        );
        assert_eq!(compact, spaced);
    }

    #[test]
    fn hash_ignores_doc_comments() {
        let plain = hash_of("fn f() { work(); }");
        let documented = hash_of("/// Does work.\n///\n/// More.\nfn f() { work(); }");
        assert_eq!(plain, documented);
    }

    #[test]
    fn hash_changes_when_the_code_changes() {
        assert_ne!(hash_of("fn f() { a(); }"), hash_of("fn f() { b(); }"));
        assert_ne!(
            hash_of("fn f() { a(); b(); }"),
            hash_of("fn f() { b(); a(); }")
        );
    }

    #[test]
    fn hash_does_not_depend_on_the_function_name_or_signature() {
        // This is what makes rename detection possible.
        assert_eq!(
            hash_of("fn old_name(x: u8) { work(x); }"),
            hash_of("pub fn new_name(x: u8) { work(x); }")
        );
    }

    #[test]
    fn hash_keeps_tree_shape() {
        assert_ne!(
            hash_of("fn f() { if c { a(); } b(); }"),
            hash_of("fn f() { if c { a(); b(); } }")
        );
    }

    #[test]
    fn nested_functions_do_not_leak_into_the_parents_hash() {
        let before = parse("fn outer() { fn inner() { 1; } inner(); }");
        let after = parse("fn outer() { fn inner() { 2; } inner(); }");
        assert_eq!(before.functions[0].body_hash, after.functions[0].body_hash);
        assert_ne!(before.functions[1].body_hash, after.functions[1].body_hash);
    }

    #[test]
    fn token_count_ignores_comments_and_grows_with_the_body() {
        let small = &parse("fn f() {}").functions[0];
        let commented = &parse("fn f() { /* nothing here */ }").functions[0];
        let large = &parse("fn f() { a(); b(); c(); }").functions[0];
        assert_eq!(small.body_tokens, commented.body_tokens);
        assert!(large.body_tokens > small.body_tokens);
        assert!(small.is_trivial());
    }

    #[test]
    fn empty_and_whitespace_only_files_have_no_functions() {
        assert_eq!(parse("").functions, Vec::<crate::extract::Function>::new());
        assert_eq!(
            parse("\n\n   \n").functions,
            Vec::<crate::extract::Function>::new()
        );
    }
}
