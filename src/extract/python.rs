//! Python: functions, methods, nested functions and classes.
//!
//! Qualified names use dots: `Config.parse`, `Outer.Inner.method`, `outer.inner`.
//! Docstrings are documentation, not code, so they are ignored by the body hash just like
//! comments are.

use tree_sitter::Node;

use super::Language;
use super::walker::{
    FunctionNode, LanguageExtractor, NodeRole, is_comment, is_comment_kind, node_text,
};

/// Reads Python source.
#[derive(Debug, Clone, Copy, Default)]
pub struct PythonExtractor;

impl LanguageExtractor for PythonExtractor {
    fn language(&self) -> Language {
        Language::Python
    }

    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_python::LANGUAGE.into()
    }

    fn separator(&self) -> &'static str {
        "."
    }

    fn function_kinds(&self) -> &'static [&'static str] {
        &["function_definition"]
    }

    fn classify<'tree>(&self, node: Node<'tree>, kind: &str, source: &[u8]) -> NodeRole<'tree> {
        match kind {
            "function_definition" => {
                function(node, source).map_or(NodeRole::Other, NodeRole::Function)
            }
            "class_definition" => node
                .child_by_field_name("name")
                .filter(|name| !name.is_missing())
                .map_or(NodeRole::Other, |name| {
                    NodeRole::Scope(node_text(name, source))
                }),
            _ => NodeRole::Other,
        }
    }

    fn is_ignorable(&self, node: Node<'_>, kind: &str, _source: &[u8]) -> bool {
        is_comment_kind(node, kind)
            || kind == ";"
            || (kind == "expression_statement" && is_docstring(node))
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

/// Whether `node` is the docstring of a function: a lone string expression that is the
/// first statement of the function's body.
fn is_docstring(node: Node<'_>) -> bool {
    if node.kind() != "expression_statement" || node.named_child_count() != 1 {
        return false;
    }
    let is_string = node
        .named_child(0)
        .is_some_and(|child| matches!(child.kind(), "string" | "concatenated_string"));
    let Some(block) = node.parent().filter(|parent| parent.kind() == "block") else {
        return false;
    };
    let owned_by_function = block
        .parent()
        .is_some_and(|owner| owner.kind() == "function_definition");
    let mut cursor = block.walk();
    let first_statement = block
        .named_children(&mut cursor)
        .find(|child| !is_comment(*child));
    is_string && owned_by_function && first_statement == Some(node)
}

#[cfg(test)]
mod tests {
    use super::super::{ParseQuality, extract};
    use super::*;

    fn parse(source: &str) -> super::super::ParsedFile {
        extract(Language::Python, source.as_bytes()).unwrap()
    }

    fn names(source: &str) -> Vec<String> {
        parse(source)
            .functions
            .into_iter()
            .map(|f| f.qualified_name)
            .collect()
    }

    #[test]
    fn free_functions_and_async_functions() {
        let file =
            parse("def alpha(x):\n    return x\n\nasync def beta(y: int) -> int:\n    return y\n");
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
                ("alpha", "def alpha(x):", 1, 2),
                ("beta", "async def beta(y: int) -> int:", 4, 5),
            ]
        );
    }

    #[test]
    fn methods_are_qualified_by_their_classes() {
        let source = "class Config:\n    def parse(self): pass\n    class Section:\n        def read(self): pass\n";
        assert_eq!(names(source), ["Config.parse", "Config.Section.read"]);
    }

    #[test]
    fn nested_functions_are_qualified_by_their_parent() {
        let source = "def outer():\n    def inner():\n        return 1\n    return inner\n";
        assert_eq!(names(source), ["outer", "outer.inner"]);
    }

    #[test]
    fn decorated_functions_and_methods_are_found() {
        let source = "@cache\ndef cached(x):\n    return x\n\nclass A:\n    @staticmethod\n    def make():\n        return A()\n";
        assert_eq!(names(source), ["cached", "A.make"]);
    }

    #[test]
    fn lambdas_are_not_functions() {
        assert_eq!(names("square = lambda x: x * x\n"), Vec::<String>::new());
    }

    #[test]
    fn conditionally_defined_functions_are_found() {
        let source = "if sys.version_info >= (3, 8):\n    def helper(): return 1\nelse:\n    def helper(): return 2\n";
        assert_eq!(names(source), ["helper", "helper"]);
    }

    #[test]
    fn property_getter_and_setter_are_distinct_by_signature() {
        let source = "class A:\n    @property\n    def x(self): return self._x\n    @x.setter\n    def x(self, value): self._x = value\n";
        let file = parse(source);
        assert_eq!(file.functions.len(), 2);
        assert_ne!(file.functions[0].signature, file.functions[1].signature);
    }

    #[test]
    fn hash_ignores_docstrings_comments_and_layout() {
        let plain = parse("def f(a):\n    return a + 1\n").functions[0].body_hash;
        let documented = parse(
            "def f(a):\n    \"\"\"Add one.\n\n    Longer text.\n    \"\"\"\n    # really\n    return a   +  1\n",
        )
        .functions[0]
            .body_hash;
        assert_eq!(plain, documented);
    }

    #[test]
    fn a_string_that_is_not_the_first_statement_is_code() {
        let with = parse("def f():\n    x = 1\n    'not a docstring'\n").functions[0].body_hash;
        let without = parse("def f():\n    x = 1\n").functions[0].body_hash;
        assert_ne!(with, without);
    }

    #[test]
    fn hash_keeps_indentation_structure() {
        let inside =
            parse("def f(c):\n    if c:\n        a()\n        b()\n").functions[0].body_hash;
        let after = parse("def f(c):\n    if c:\n        a()\n    b()\n").functions[0].body_hash;
        assert_ne!(inside, after);
    }

    #[test]
    fn hash_is_independent_of_the_name() {
        assert_eq!(
            parse("def old(x):\n    return work(x)\n").functions[0].body_hash,
            parse("def new(x):\n    return work(x)\n").functions[0].body_hash
        );
    }

    #[test]
    fn errors_inside_a_function_are_local() {
        let file = parse("def old(:\n    pass\n\ndef fine():\n    return 1\n");
        assert_eq!(file.quality, ParseQuality::LocalErrors);
        assert!(file.quality.is_trustworthy());
        assert_eq!(file.functions.len(), 2);
    }

    #[test]
    fn garbage_between_functions_is_structural_damage() {
        let file = parse("def a():\n    pass\n\n)))\n\ndef b():\n    pass\n");
        assert_eq!(file.quality, ParseQuality::SyntaxErrors);
        assert!(!file.quality.is_trustworthy());
        assert!(file.functions.iter().any(|f| f.name == "b"));
    }

    #[test]
    fn python_two_syntax_is_understood_by_the_grammar() {
        // tree-sitter-python still parses print statements, `except A, e` and backticks,
        // so legacy repositories do not drown in "syntax error" quality flags.
        let file = parse("def old():\n    print 'hello'\n    raise ValueError, 'boom'\n");
        assert_eq!(file.quality, ParseQuality::Clean);
    }

    #[test]
    fn semicolons_between_statements_are_layout() {
        let one_line = parse("def f():\n    a(); b()\n").functions[0].body_hash;
        let two_lines = parse("def f():\n    a()\n    b()\n").functions[0].body_hash;
        assert_eq!(one_line, two_lines);
    }
}
