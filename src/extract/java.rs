//! Java: methods and constructors of classes, interfaces, enums, records and annotations.
//!
//! Qualified names use dots (`Outer.Inner.method`). Overloads share a qualified name and
//! differ in their signature; the lifecycle layer tells them apart by that. Lambdas and
//! the methods of anonymous classes are not tracked: they have no names of their own.

use tree_sitter::Node;

use super::Language;
use super::walker::{FunctionNode, LanguageExtractor, NodeRole, node_text};

/// Reads Java source.
#[derive(Debug, Clone, Copy, Default)]
pub struct JavaExtractor;

impl LanguageExtractor for JavaExtractor {
    fn language(&self) -> Language {
        Language::Java
    }

    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
    }

    fn separator(&self) -> &'static str {
        "."
    }

    fn function_kinds(&self) -> &'static [&'static str] {
        &[
            "method_declaration",
            "constructor_declaration",
            "compact_constructor_declaration",
        ]
    }

    fn classify<'tree>(&self, node: Node<'tree>, kind: &str, source: &[u8]) -> NodeRole<'tree> {
        match kind {
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration" => node
                .child_by_field_name("name")
                .filter(|name| !name.is_missing())
                .map_or(NodeRole::Other, |name| {
                    NodeRole::Scope(node_text(name, source))
                }),
            "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration" => {
                function(node, source).map_or(NodeRole::Other, NodeRole::Function)
            }
            // Anonymous or unnamed code, and declarations that cannot hold methods.
            "lambda_expression"
            | "object_creation_expression"
            | "enum_constant"
            | "field_declaration"
            | "static_initializer"
            | "import_declaration"
            | "package_declaration"
            | "line_comment"
            | "block_comment" => NodeRole::Skip,
            _ => NodeRole::Other,
        }
    }

    // Local and anonymous classes inside method bodies are deliberately not tracked.
    fn tracks_nested_functions(&self) -> bool {
        false
    }
}

fn function<'tree>(node: Node<'tree>, source: &[u8]) -> Option<FunctionNode<'tree>> {
    let name = node
        .child_by_field_name("name")
        .filter(|n| !n.is_missing())?;
    Some(FunctionNode {
        name: node_text(name, source),
        qualifier: None,
        // Abstract and interface methods have no body: nothing to track.
        body: node.child_by_field_name("body")?,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{ParseQuality, extract};
    use super::*;

    fn parse(source: &str) -> super::super::ParsedFile {
        extract(Language::Java, source.as_bytes()).unwrap()
    }

    fn names(source: &str) -> Vec<String> {
        parse(source)
            .functions
            .into_iter()
            .map(|f| f.qualified_name)
            .collect()
    }

    #[test]
    fn methods_and_constructors() {
        let source = "public class Config {\n    public Config() { init(); }\n    public static Config parse(String path) throws IOException {\n        return new Config();\n    }\n}\n";
        let file = parse(source);
        assert_eq!(file.quality, ParseQuality::Clean);
        let found: Vec<_> = file
            .functions
            .iter()
            .map(|f| (f.qualified_name.as_str(), f.signature.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("Config.Config", "public Config()"),
                (
                    "Config.parse",
                    "public static Config parse(String path) throws IOException"
                ),
            ]
        );
        assert_eq!(
            (file.functions[1].lines.start, file.functions[1].lines.end),
            (3, 5)
        );
    }

    #[test]
    fn nested_types_are_part_of_the_name() {
        let source = "class Outer { class Inner { void m() { a(); } } static class Nested { void n() { b(); } } }";
        assert_eq!(names(source), ["Outer.Inner.m", "Outer.Nested.n"]);
    }

    #[test]
    fn overloads_share_a_name_and_differ_in_signature() {
        let source = "class A { void put(int x) { a(); } void put(String x) { b(); } }";
        let file = parse(source);
        assert_eq!(
            file.functions[0].qualified_name,
            file.functions[1].qualified_name
        );
        assert_eq!(file.functions[0].signature, "void put(int x)");
        assert_eq!(file.functions[1].signature, "void put(String x)");
    }

    #[test]
    fn interfaces_enums_and_records() {
        let source = "interface Shape { double area(); default String label() { return \"shape\"; } }\nenum Color { RED, GREEN; Color next() { return RED; } }\nrecord Point(int x, int y) { int sum() { return x + y; } }\n";
        assert_eq!(names(source), ["Shape.label", "Color.next", "Point.sum"]);
    }

    #[test]
    fn generic_methods_keep_their_type_parameters_in_the_signature() {
        let file = parse("class A { <T extends Comparable<T>> T max(T a, T b) { return a; } }");
        assert_eq!(
            file.functions[0].signature,
            "<T extends Comparable<T>> T max(T a, T b)"
        );
    }

    #[test]
    fn abstract_methods_lambdas_and_anonymous_classes_are_not_tracked() {
        let source = "abstract class A {\n  abstract void todo();\n  Runnable r = () -> run();\n  Object o = new Object() { public String toString() { return \"x\"; } };\n  void real() { Runnable q = () -> go(); }\n}";
        assert_eq!(names(source), ["A.real"]);
    }

    #[test]
    fn hash_ignores_comments_and_javadoc() {
        let plain = parse("class A { int f() { return 1; } }").functions[0].body_hash;
        let commented = parse("class A {\n  /** Docs. */\n  int f() {\n    // one\n    return /* really */ 1;\n  }\n}").functions[0].body_hash;
        assert_eq!(plain, commented);
    }

    #[test]
    fn latin1_sources_are_decoded_instead_of_rejected() {
        // `// Grüße` in Latin-1 is invalid UTF-8; the method must still be found.
        let source = b"class A {\n  // Gr\xfc\xdfe\n  void m() { a(); }\n}\n";
        let file = extract(Language::Java, source).unwrap();
        assert_eq!(file.quality, ParseQuality::Clean);
        assert_eq!(file.functions[0].qualified_name, "A.m");
    }

    #[test]
    fn errors_inside_a_method_are_local() {
        let file = parse("class A { void ok() { a(); } void bad( { } }");
        assert_eq!(file.quality, ParseQuality::LocalErrors);
    }

    #[test]
    fn garbage_between_members_is_structural_damage() {
        let file = parse("class A { void ok() { a(); } @@@ ### void other() { b(); } }");
        assert_eq!(file.quality, ParseQuality::SyntaxErrors);
    }
}
