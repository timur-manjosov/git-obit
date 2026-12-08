//! Go: package-level functions and methods.
//!
//! Methods are qualified by their receiver type with pointers and type arguments
//! stripped, so `func (c *Config) Parse()` and `func (c Config) Parse()` are both
//! `Config.Parse`. Function literals are expressions, not declarations, and are ignored.

use tree_sitter::Node;

use super::Language;
use super::walker::{FunctionNode, LanguageExtractor, NodeRole, is_comment_kind, node_text};

/// How deep [`base_type_name`] unwraps pointers and parentheses.
const MAX_TYPE_DEPTH: u32 = 8;

/// Reads Go source.
#[derive(Debug, Clone, Copy, Default)]
pub struct GoExtractor;

impl LanguageExtractor for GoExtractor {
    fn language(&self) -> Language {
        Language::Go
    }

    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_go::LANGUAGE.into()
    }

    fn separator(&self) -> &'static str {
        "."
    }

    fn function_kinds(&self) -> &'static [&'static str] {
        &["function_declaration", "method_declaration"]
    }

    fn classify<'tree>(&self, node: Node<'tree>, kind: &str, source: &[u8]) -> NodeRole<'tree> {
        match kind {
            "function_declaration" => {
                function(node, source, None).map_or(NodeRole::Other, NodeRole::Function)
            }
            "method_declaration" => function(node, source, receiver_type(node, source))
                .map_or(NodeRole::Other, NodeRole::Function),
            "type_declaration" | "import_declaration" | "const_declaration" | "var_declaration"
            | "package_clause" | "comment" => NodeRole::Skip,
            _ => NodeRole::Other,
        }
    }

    // Go cannot nest named functions, so bodies hold nothing to find.
    fn tracks_nested_functions(&self) -> bool {
        false
    }

    // `a; b` and two lines are the same program (gofmt turns one into the other), so
    // statement terminators are layout, not code.
    fn is_ignorable(&self, node: Node<'_>, kind: &str, _source: &[u8]) -> bool {
        is_comment_kind(node, kind) || matches!(kind, ";" | "\n")
    }
}

fn function<'tree>(
    node: Node<'tree>,
    source: &[u8],
    qualifier: Option<String>,
) -> Option<FunctionNode<'tree>> {
    let name = node
        .child_by_field_name("name")
        .filter(|n| !n.is_missing())?;
    Some(FunctionNode {
        name: node_text(name, source),
        qualifier,
        // A declaration without a body is implemented elsewhere (assembly, linkname).
        body: node.child_by_field_name("body")?,
    })
}

fn receiver_type(method: Node<'_>, source: &[u8]) -> Option<String> {
    let receiver = method.child_by_field_name("receiver")?;
    let mut cursor = receiver.walk();
    let declaration = receiver
        .named_children(&mut cursor)
        .find(|child| child.kind() == "parameter_declaration")?;
    let receiver_type = declaration.child_by_field_name("type")?;
    Some(base_type_name(receiver_type, source, MAX_TYPE_DEPTH))
}

/// `*Config` → `Config`, `Stack[T]` → `Stack`.
fn base_type_name(node: Node<'_>, source: &[u8], depth: u32) -> String {
    let wrapped = match node.kind() {
        "generic_type" => node.child_by_field_name("type"),
        "pointer_type" | "parenthesized_type" => node.named_child(0),
        _ => None,
    };
    match wrapped {
        Some(inner) if depth > 0 => base_type_name(inner, source, depth - 1),
        _ => node_text(node, source),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ParseQuality, extract};
    use super::*;

    fn parse(source: &str) -> super::super::ParsedFile {
        extract(Language::Go, source.as_bytes()).unwrap()
    }

    fn names(source: &str) -> Vec<String> {
        parse(source)
            .functions
            .into_iter()
            .map(|f| f.qualified_name)
            .collect()
    }

    #[test]
    fn functions_and_their_signatures() {
        let file = parse("package p\n\nfunc Add(a, b int) int {\n\treturn a + b\n}\n");
        assert_eq!(file.quality, ParseQuality::Clean);
        let function = &file.functions[0];
        assert_eq!(function.qualified_name, "Add");
        assert_eq!(function.signature, "func Add(a, b int) int");
        assert_eq!((function.lines.start, function.lines.end), (3, 5));
    }

    #[test]
    fn methods_are_qualified_by_their_receiver_without_pointer() {
        let source = "package p\nfunc (c *Config) Parse() {}\nfunc (c Config) Name() string { return \"\" }\nfunc (Config) Unnamed() {}\n";
        assert_eq!(
            names(source),
            ["Config.Parse", "Config.Name", "Config.Unnamed"]
        );
    }

    #[test]
    fn generic_receivers_and_generic_functions() {
        let source = "package p\nfunc (s *Stack[T]) Push(x T) { s.items = append(s.items, x) }\nfunc Map[T, U any](xs []T, f func(T) U) []U { return nil }\n";
        assert_eq!(names(source), ["Stack.Push", "Map"]);
    }

    #[test]
    fn repeated_init_functions_are_all_reported() {
        assert_eq!(
            names("package p\nfunc init() { a() }\nfunc init() { b() }\n"),
            ["init", "init"]
        );
    }

    #[test]
    fn interfaces_literals_and_bodyless_declarations_are_ignored() {
        let source = "package p\ntype Reader interface { Read() error }\nvar handler = func() { run() }\nfunc external()\nfunc real() { run() }\n";
        assert_eq!(names(source), ["real"]);
    }

    #[test]
    fn hash_ignores_comments_and_layout_but_not_code() {
        let tidy = parse("package p\nfunc f() int { x := 1; return x }\n").functions[0].body_hash;
        let loose =
            parse("package p\nfunc f() int {\n\t// one\n\tx := 1 /* inline */\n\n\treturn x\n}\n")
                .functions[0]
                .body_hash;
        let changed =
            parse("package p\nfunc f() int { x := 2; return x }\n").functions[0].body_hash;
        assert_eq!(tidy, loose);
        assert_ne!(tidy, changed);
    }

    #[test]
    fn hash_is_independent_of_the_name_and_receiver() {
        assert_eq!(
            parse("package p\nfunc Old() { work() }\n").functions[0].body_hash,
            parse("package p\nfunc (c *C) New() { work() }\n").functions[0].body_hash
        );
    }

    #[test]
    fn syntax_errors_are_flagged() {
        let file = parse("package p\nfunc good() { a() }\nfunc broken( {\n");
        assert_eq!(file.quality, ParseQuality::SyntaxErrors);
    }
}
