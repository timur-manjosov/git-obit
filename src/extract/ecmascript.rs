//! JavaScript and TypeScript (including JSX and TSX): functions, methods, named arrow
//! functions, classes and namespaces.
//!
//! Qualified names use dots: `Config.parse`, `Outer.Inner.method`, `outer.inner`. Three
//! grammars read three dialects (TypeScript's `<T>x` casts and JSX cannot share one), and
//! one classifier serves them all, because their syntax trees agree on everything that
//! matters here.
//!
//! What counts as a function:
//!
//! * `function` declarations (also generators and `async` ones) and methods (including
//!   getters, setters and object-literal methods);
//! * function and arrow-function *values* with a name: `const parse = (s) => …`,
//!   class fields `handle = () => …`, and `Foo.prototype.bar = function () {}` — but only
//!   at the top of a module, a namespace or a class. Inside a function body they are
//!   closures and belong to their parent's body, like callbacks.
//!
//! Minified and bundled files are not read at all (see [`looks_generated`]): their
//! functions are machine-written and their changes are noise.

use tree_sitter::Node;

use super::Language;
use super::walker::{FunctionNode, LanguageExtractor, NodeRole, is_comment_kind, node_text};

/// Files whose lines are longer than this on average are minified. (A single long line
/// is no sign: tests and tables embed long strings.)
const MINIFIED_AVERAGE_LINE_BYTES: usize = 300;
/// How far from the start and the end markers of generated code are looked for.
const MARKER_WINDOW_BYTES: usize = 1024;

/// Reads JavaScript (`.js`, `.jsx`, `.mjs`, `.cjs`).
#[derive(Debug, Clone, Copy, Default)]
pub struct JavaScriptExtractor;

/// Reads TypeScript (`.ts`, `.mts`, `.cts`).
#[derive(Debug, Clone, Copy, Default)]
pub struct TypeScriptExtractor;

/// Reads TypeScript with JSX (`.tsx`).
#[derive(Debug, Clone, Copy, Default)]
pub struct TsxExtractor;

/// The node kinds every dialect reports as functions: they are always named. Arrow
/// functions and function expressions are only functions when something names them, so
/// they stay in their parent's body hash.
const FUNCTION_KINDS: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "method_definition",
];

macro_rules! ecmascript_extractor {
    ($extractor:ty, $language:expr, $grammar:expr) => {
        impl LanguageExtractor for $extractor {
            fn language(&self) -> Language {
                $language
            }

            fn grammar(&self) -> tree_sitter::Language {
                $grammar.into()
            }

            fn separator(&self) -> &'static str {
                "."
            }

            fn function_kinds(&self) -> &'static [&'static str] {
                FUNCTION_KINDS
            }

            fn classify<'tree>(
                &self,
                node: Node<'tree>,
                kind: &str,
                source: &[u8],
            ) -> NodeRole<'tree> {
                classify(node, kind, source)
            }

            fn is_ignorable(&self, node: Node<'_>, kind: &str, _source: &[u8]) -> bool {
                // Semicolons are optional and trailing commas a formatter's whim; the tree
                // shape already separates statements and arguments.
                is_comment_kind(node, kind) || matches!(kind, ";" | ",")
            }

            fn looks_generated(&self, text: &str) -> bool {
                looks_generated(text)
            }
        }
    };
}

ecmascript_extractor!(
    JavaScriptExtractor,
    Language::JavaScript,
    tree_sitter_javascript::LANGUAGE
);
ecmascript_extractor!(
    TypeScriptExtractor,
    Language::TypeScript,
    tree_sitter_typescript::LANGUAGE_TYPESCRIPT
);
ecmascript_extractor!(
    TsxExtractor,
    Language::Tsx,
    tree_sitter_typescript::LANGUAGE_TSX
);

fn classify<'tree>(node: Node<'tree>, kind: &str, source: &[u8]) -> NodeRole<'tree> {
    match kind {
        "function_declaration" | "generator_function_declaration" | "method_definition" => {
            declared(node, source).map_or(NodeRole::Other, NodeRole::Function)
        }
        "variable_declarator" => named_value(node, "name", "value", source)
            .filter(|_| at_module_level(node.parent()))
            .map_or(NodeRole::Other, NodeRole::Function),
        // `field_definition` (JavaScript) names its property `property`, TypeScript's
        // `public_field_definition` calls it `name`.
        "field_definition" => named_value(node, "property", "value", source)
            .map_or(NodeRole::Other, NodeRole::Function),
        "public_field_definition" => {
            named_value(node, "name", "value", source).map_or(NodeRole::Other, NodeRole::Function)
        }
        "assignment_expression" => assigned(node, source)
            .filter(|_| {
                node.parent()
                    .is_some_and(|statement| statement.kind() == "expression_statement")
                    && at_module_level(node.parent())
            })
            .map_or(NodeRole::Other, NodeRole::Function),
        "class_declaration"
        | "class"
        | "abstract_class_declaration"
        | "internal_module"
        | "module" => node
            .child_by_field_name("name")
            .filter(|name| !name.is_missing())
            .map_or(NodeRole::Other, |name| {
                NodeRole::Scope(unquote(&node_text(name, source)))
            }),
        "import_statement"
        | "interface_declaration"
        | "type_alias_declaration"
        | "enum_declaration"
        | "ambient_declaration"
        | "string"
        | "template_string"
        | "regex"
        | "comment" => NodeRole::Skip,
        _ => NodeRole::Other,
    }
}

/// A declaration with its own `name` and `body`: functions and methods.
fn declared<'tree>(node: Node<'tree>, source: &[u8]) -> Option<FunctionNode<'tree>> {
    let name = node
        .child_by_field_name("name")
        .filter(|name| !name.is_missing())?;
    Some(FunctionNode {
        name: unquote(&node_text(name, source)),
        qualifier: None,
        body: node.child_by_field_name("body")?,
    })
}

/// `name = <function value>`: a declarator or a class field.
fn named_value<'tree>(
    node: Node<'tree>,
    name_field: &str,
    value_field: &str,
    source: &[u8],
) -> Option<FunctionNode<'tree>> {
    let name = node
        .child_by_field_name(name_field)
        .filter(|name| !name.is_missing())?;
    if !matches!(
        name.kind(),
        "identifier" | "property_identifier" | "private_property_identifier" | "string"
    ) {
        return None; // Destructuring patterns and computed names.
    }
    Some(FunctionNode {
        name: unquote(&node_text(name, source)),
        qualifier: None,
        body: function_value(node.child_by_field_name(value_field)?)?,
    })
}

/// `Foo.prototype.bar = function () {}`, `exports.parse = (s) => …`.
fn assigned<'tree>(node: Node<'tree>, source: &[u8]) -> Option<FunctionNode<'tree>> {
    let target = node
        .child_by_field_name("left")
        .filter(|left| left.kind() == "member_expression")?;
    let property = target
        .child_by_field_name("property")
        .filter(|property| property.kind() == "property_identifier")?;
    let body = function_value(node.child_by_field_name("right")?)?;
    let object = target.child_by_field_name("object")?;
    let owner = node_text(object, source);
    let name = node_text(property, source);
    if owner == "module" && name == "exports" {
        return None; // `module.exports = function () {}`: the module itself, unnamed.
    }
    let owner = owner.strip_suffix(".prototype").unwrap_or(&owner);
    let is_plain_path = !owner.is_empty()
        && owner.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        });
    let qualifier = (is_plain_path && !matches!(owner, "exports" | "module.exports" | "this"))
        .then(|| owner.to_owned());
    Some(FunctionNode {
        name,
        qualifier,
        body,
    })
}

/// The body of a function-valued expression, if it is one.
fn function_value(value: Node<'_>) -> Option<Node<'_>> {
    match value.kind() {
        "arrow_function" | "function_expression" | "function" | "generator_function" => {
            value.child_by_field_name("body")
        }
        _ => None,
    }
}

/// Whether a declaration (`node` is the declarator's or expression's parent chain start)
/// sits at the top of a module or a namespace, not inside a function.
fn at_module_level(node: Option<Node<'_>>) -> bool {
    // declarator → declaration (or expression → statement) → [export] → program / namespace
    let Some(mut up) = node.and_then(|node| node.parent()) else {
        return false;
    };
    if up.kind() == "export_statement" {
        let Some(parent) = up.parent() else {
            return false;
        };
        up = parent;
    }
    match up.kind() {
        "program" => true,
        "statement_block" => up
            .parent()
            .is_some_and(|owner| matches!(owner.kind(), "internal_module" | "module")),
        _ => false,
    }
}

/// `'get'` → `get`: method and module names may be string literals.
fn unquote(text: &str) -> String {
    let trimmed = text.trim();
    for quote in ['"', '\'', '`'] {
        if let Some(inner) = trimmed
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner.to_owned();
        }
    }
    trimmed.to_owned()
}

/// Whether a JavaScript or TypeScript file was written by a machine: minified (very long
/// lines), a webpack bundle, compiled output with a source map, or marked `@generated`.
///
/// ```
/// use git_obit::extract::{Language, ParseQuality, SkipReason, extract};
///
/// let minified = format!("function a(){{{}}}", "x();".repeat(400));
/// let file = extract(Language::JavaScript, minified.as_bytes())?;
/// assert_eq!(file.quality, ParseQuality::Skipped(SkipReason::Generated));
///
/// let written = "export function parse(s) {\n  return s.trim();\n}\n";
/// assert_eq!(extract(Language::JavaScript, written.as_bytes())?.functions.len(), 1);
/// # Ok::<(), git_obit::extract::ExtractError>(())
/// ```
#[must_use]
pub fn looks_generated(text: &str) -> bool {
    let bytes = text.as_bytes();
    let head = &bytes[..bytes.len().min(MARKER_WINDOW_BYTES)];
    let tail = &bytes[bytes.len().saturating_sub(MARKER_WINDOW_BYTES)..];
    if contains(head, b"@generated") || contains(head, b"webpackBootstrap") {
        return true;
    }
    if contains(tail, b"# sourceMappingURL=") || contains(tail, b"@ sourceMappingURL=") {
        return true;
    }
    // `lines` does not count a final newline as the start of another line.
    let lines = text.lines().count().max(1);
    bytes.len() > MINIFIED_AVERAGE_LINE_BYTES && bytes.len() / lines > MINIFIED_AVERAGE_LINE_BYTES
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::super::{ParseQuality, ParsedFile, SkipReason, extract};
    use super::*;

    fn parse(language: Language, source: &str) -> ParsedFile {
        extract(language, source.as_bytes()).unwrap()
    }

    fn names(language: Language, source: &str) -> Vec<String> {
        let file = parse(language, source);
        assert_eq!(file.quality, ParseQuality::Clean, "{source}");
        file.functions
            .into_iter()
            .map(|f| f.qualified_name)
            .collect()
    }

    #[test]
    fn functions_generators_and_async_functions() {
        let source = "function alpha(x) {\n  return x;\n}\nasync function beta() { await x(); }\nfunction* gamma() { yield 1; }\nexport default function delta() { return 2; }\n";
        assert_eq!(
            names(Language::JavaScript, source),
            ["alpha", "beta", "gamma", "delta"]
        );
        let file = parse(Language::JavaScript, source);
        let alpha = &file.functions[0];
        assert_eq!(alpha.signature, "function alpha(x)");
        assert_eq!((alpha.lines.start, alpha.lines.end), (1, 3));
    }

    #[test]
    fn methods_are_qualified_by_their_class() {
        let source = "class Config {\n  constructor() { this.a = 1; }\n  get size() { return 1; }\n  set size(v) { this.s = v; }\n  static load() { return new Config(); }\n  #secret() { return 2; }\n}\n";
        assert_eq!(
            names(Language::JavaScript, source),
            [
                "Config.constructor",
                "Config.size",
                "Config.size",
                "Config.load",
                "Config.#secret"
            ]
        );
    }

    #[test]
    fn named_arrow_functions_count_at_the_top_but_not_inside_functions() {
        let source = "export const parse = (s) => s.trim();\nconst load = async function () { return 1; };\nlet { a } = obj;\nfunction outer() {\n  const local = () => 1;\n  items.forEach((x) => use(x));\n  function inner() { return 2; }\n  return local() + inner();\n}\n";
        assert_eq!(
            names(Language::JavaScript, source),
            ["parse", "load", "outer", "outer.inner"]
        );
    }

    #[test]
    fn class_fields_and_prototype_assignments_are_functions() {
        let source = "class View {\n  handle = (e) => { this.on(e); };\n  count = 0;\n}\nWidget.prototype.render = function () { return 1; };\nexports.helper = (x) => x + 1;\nmodule.exports = function () { return 0; };\n";
        assert_eq!(
            names(Language::JavaScript, source),
            ["View.handle", "Widget.render", "helper"]
        );
    }

    #[test]
    fn object_literal_methods_are_found_without_a_scope() {
        let source =
            "export default {\n  data() { return {}; },\n  'quoted-name'() { return 1; },\n};\n";
        assert_eq!(names(Language::JavaScript, source), ["data", "quoted-name"]);
    }

    #[test]
    fn typescript_classes_namespaces_overloads_and_abstract_methods() {
        let source = "namespace Util {\n  export function pad(s: string): string { return s; }\n}\nabstract class Shape {\n  abstract area(): number;\n  private describe(): string { return `${this.area()}`; }\n}\nfunction parse(x: string): number;\nfunction parse(x: number): number;\nfunction parse(x: any): number { return Number(x); }\ninterface Ignored { method(): void }\nexport class Handler<T> {\n  public run = async (input: T): Promise<void> => { await go(input); };\n}\n";
        assert_eq!(
            names(Language::TypeScript, source),
            ["Util.pad", "Shape.describe", "parse", "Handler.run"]
        );
        let file = parse(Language::TypeScript, source);
        assert_eq!(file.functions[1].signature, "private describe(): string");
    }

    #[test]
    fn tsx_reads_jsx_and_generics() {
        let source = "export function App<T,>({ items }: Props<T>) {\n  return <ul>{items.map((i) => <li key={i}>{i}</li>)}</ul>;\n}\nexport const Button = (p: Props) => <button onClick={p.go}>{p.label}</button>;\n";
        assert_eq!(names(Language::Tsx, source), ["App", "Button"]);
        // The same source is not TypeScript: JSX needs the TSX grammar.
        assert_ne!(
            parse(Language::TypeScript, source).quality,
            ParseQuality::Clean
        );
    }

    #[test]
    fn jsx_in_plain_javascript_files() {
        let source =
            "export default function App() {\n  return <div className=\"x\">{1}</div>;\n}\n";
        assert_eq!(names(Language::JavaScript, source), ["App"]);
    }

    #[test]
    fn comments_semicolons_and_trailing_commas_do_not_change_the_hash() {
        let plain = parse(
            Language::TypeScript,
            "function f(a: number, b: number) { return g(a, b) }",
        );
        let styled = parse(
            Language::TypeScript,
            "function f(a: number, b: number) {\n  // add them\n  return g(\n    a,\n    b,\n  ); /* done */\n}",
        );
        assert_eq!(plain.functions[0].body_hash, styled.functions[0].body_hash);
        let different = parse(
            Language::TypeScript,
            "function f(a: number, b: number) { return g(b, a) }",
        );
        assert_ne!(
            plain.functions[0].body_hash,
            different.functions[0].body_hash
        );
    }

    #[test]
    fn a_rename_keeps_the_hash_and_nested_functions_stay_out() {
        let before = parse(
            Language::JavaScript,
            "function load() { function helper() { return 1; } return helper() + 2; }",
        );
        let after = parse(
            Language::JavaScript,
            "function read() { function helper() { return 9; } return helper() + 2; }",
        );
        assert_eq!(before.functions[0].body_hash, after.functions[0].body_hash);
        assert_ne!(before.functions[1].body_hash, after.functions[1].body_hash);
    }

    #[test]
    fn syntax_errors_are_reported() {
        let file = parse(
            Language::JavaScript,
            "function ok() { return 1; }\nfunction broken( {\n",
        );
        assert_ne!(file.quality, ParseQuality::Clean);
        assert!(file.functions.iter().any(|f| f.name == "ok"));
    }

    #[test]
    fn minified_bundled_and_compiled_files_are_skipped() {
        let generated = ParseQuality::Skipped(SkipReason::Generated);
        let minified = format!("!function(e){{{}}}(window);", "var a=e.b(c,d);".repeat(100));
        assert_eq!(parse(Language::JavaScript, &minified).quality, generated);
        let bundle = "/******/ (() => { // webpackBootstrap\n/******/ \tvar __webpack_modules__ = {};\nfunction a() { return 1; }\n/******/ })();\n";
        assert_eq!(parse(Language::JavaScript, bundle).quality, generated);
        let compiled = "\"use strict\";\nfunction parse(s) {\n    return s.trim();\n}\n//# sourceMappingURL=parse.js.map\n";
        assert_eq!(parse(Language::JavaScript, compiled).quality, generated);
        let marked = "// @generated by protoc-gen-ts\nexport function decode() { return 1; }\n";
        assert_eq!(parse(Language::TypeScript, marked).quality, generated);
        // Three lines of 350 bytes each, the last ended by a newline: still minified.
        let three = format!("{0}\n{0}\n{0}\n", "x".repeat(349));
        assert!(looks_generated(&three));
        assert!(!looks_generated(&"x".repeat(300)));

        // Ordinary code with a long line here and there is read.
        let normal = format!(
            "const TABLE = \"{}\";\nfunction lookup(i) {{\n  return TABLE[i];\n}}\n{}",
            "x".repeat(40_000),
            "function pad() { return 1; }\n".repeat(200)
        );
        assert_eq!(
            parse(Language::JavaScript, &normal).quality,
            ParseQuality::Clean
        );
    }

    #[test]
    fn unquote_strips_one_pair_of_quotes() {
        assert_eq!(unquote("'get'"), "get");
        assert_eq!(unquote("\"a b\""), "a b");
        assert_eq!(unquote("plain"), "plain");
        assert_eq!(unquote("'unbalanced"), "'unbalanced");
    }
}
