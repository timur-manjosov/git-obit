//! The language-independent part of extraction: walk a syntax tree, keep track of the
//! enclosing scopes, and compute normalized body hashes.
//!
//! A language only has to answer one question per node: what are you? (see
//! [`LanguageExtractor::classify`]). Everything else lives here, so a new language is
//! one `classify` function plus tests.

use tree_sitter::Node;
use xxhash_rust::xxh3::Xxh3;

use super::function::MAX_SIGNATURE_CHARS;
use super::{BodyHash, Function, Language, LineSpan};

// Markers mixed into the body hash so that tree *shape* is part of it, not only the
// sequence of tokens. Without them `if x: a()` / `b()` and `if x: a(); b()` would collide.
const NODE_OPEN: u8 = 0x01;
const NODE_CLOSE: u8 = 0x02;
const TOKEN_END: u8 = 0x03;

/// A function found in the syntax tree, as reported by [`LanguageExtractor::classify`].
#[derive(Debug)]
pub struct FunctionNode<'tree> {
    /// The simple identifier.
    pub name: String,
    /// A qualifier the function brings along itself, such as the receiver type of a Go
    /// method. Enclosing *scopes* qualify the name on top of this.
    pub qualifier: Option<String>,
    /// The body node; its normalized tokens become the body hash.
    pub body: Node<'tree>,
}

/// What a syntax node means for extraction.
#[derive(Debug)]
pub enum NodeRole<'tree> {
    /// A function with a body.
    Function(FunctionNode<'tree>),
    /// Opens a named scope (`impl Foo`, `class Bar`, `mod baz`); functions found inside
    /// are qualified with it.
    Scope(String),
    /// Nothing special: keep looking at the children.
    Other,
    /// Nothing inside can matter: do not descend. Cheap pruning for things like
    /// `use` declarations, struct bodies and string literals.
    Skip,
}

/// Teaches the generic walker how to read one language.
///
/// Implementations are stateless and cheap; see `rust.rs` for a complete example and
/// `CONTRIBUTING.md` for the checklist when adding a language.
pub trait LanguageExtractor: Sync {
    /// The language this extractor reads.
    fn language(&self) -> Language;

    /// The tree-sitter grammar.
    fn grammar(&self) -> tree_sitter::Language;

    /// What separates scope names in qualified names: `::` for Rust, `.` elsewhere.
    fn separator(&self) -> &'static str;

    /// Node kinds that [`classify`](Self::classify) reports as functions. Used to keep
    /// nested functions out of their parent's body hash.
    fn function_kinds(&self) -> &'static [&'static str];

    /// Decides what `node` is. Called for every node of the tree, so check
    /// `node.kind()` first and return [`NodeRole::Other`] quickly.
    fn classify<'tree>(&self, node: Node<'tree>, source: &[u8]) -> NodeRole<'tree>;

    /// Whether to look for functions inside function bodies (nested `fn`, inner `def`).
    /// Go and Java have no named nested functions worth tracking, so they say no, which
    /// also saves walking every statement of every method.
    fn tracks_nested_functions(&self) -> bool {
        true
    }

    /// Whether `node` is noise that must not influence the body hash: comments by
    /// default, plus docstrings in Python.
    fn is_ignorable(&self, node: Node<'_>, _source: &[u8]) -> bool {
        is_comment(node)
    }
}

/// Whether the node is a comment (of any flavour) according to the grammar.
#[must_use]
pub fn is_comment(node: Node<'_>) -> bool {
    node.is_extra() || node.kind().contains("comment")
}

/// The source text of a node (lossy: the source is valid UTF-8 by construction, and the
/// fallback only guards against a bug in a grammar's byte ranges).
#[must_use]
pub fn node_text(node: Node<'_>, source: &[u8]) -> String {
    String::from_utf8_lossy(source.get(node.byte_range()).unwrap_or_default()).into_owned()
}

/// Collapses runs of whitespace to single spaces.
#[must_use]
pub fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Finds all functions in the tree under `root`, in source order.
///
/// The traversal is iterative on purpose: generated code can nest thousands of levels
/// deep, and a recursive walk would overflow the stack on exactly the files that are
/// hardest to debug.
pub(super) fn collect_functions(
    extractor: &dyn LanguageExtractor,
    root: Node<'_>,
    source: &[u8],
) -> Vec<Function> {
    let mut functions = Vec::new();
    let mut scopes: Vec<String> = Vec::new();
    // One entry per ancestor currently open: did it push a scope that must be popped
    // when we climb back out?
    let mut pushed_scope_stack: Vec<bool> = Vec::new();
    let mut cursor = root.walk();

    'walk: loop {
        let node = cursor.node();
        let (pushed_scope, descend) = visit(extractor, node, source, &mut scopes, &mut functions);

        if descend && cursor.goto_first_child() {
            pushed_scope_stack.push(pushed_scope);
            continue 'walk;
        }
        if pushed_scope {
            scopes.pop();
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
            if pushed_scope_stack.pop() == Some(true) {
                scopes.pop();
            }
        }
    }
    functions
}

/// Looks at one node. Returns whether a scope was pushed and whether to descend.
fn visit(
    extractor: &dyn LanguageExtractor,
    node: Node<'_>,
    source: &[u8],
    scopes: &mut Vec<String>,
    functions: &mut Vec<Function>,
) -> (bool, bool) {
    match extractor.classify(node, source) {
        NodeRole::Function(found) => {
            let descend = extractor.tracks_nested_functions();
            let name = found.name.clone();
            functions.push(build_function(extractor, node, found, scopes, source));
            if descend {
                scopes.push(name);
            }
            (descend, descend)
        }
        NodeRole::Scope(name) => {
            scopes.push(name);
            (true, true)
        }
        NodeRole::Other => (false, true),
        NodeRole::Skip => (false, false),
    }
}

fn build_function(
    extractor: &dyn LanguageExtractor,
    node: Node<'_>,
    found: FunctionNode<'_>,
    scopes: &[String],
    source: &[u8],
) -> Function {
    let (body_hash, body_tokens) = hash_body(extractor, found.body, source);
    Function {
        qualified_name: qualify(scopes, found.qualifier.as_deref(), &found.name, extractor),
        name: found.name,
        signature: signature(node, found.body, source),
        lines: LineSpan {
            start: line_of(node.start_position().row),
            end: line_of(node.end_position().row),
        },
        body_hash,
        body_tokens,
    }
}

fn line_of(zero_based_row: usize) -> u32 {
    u32::try_from(zero_based_row).map_or(u32::MAX, |row| row.saturating_add(1))
}

fn qualify(
    scopes: &[String],
    qualifier: Option<&str>,
    name: &str,
    extractor: &dyn LanguageExtractor,
) -> String {
    let separator = extractor.separator();
    scopes
        .iter()
        .map(String::as_str)
        .chain(qualifier)
        .chain(std::iter::once(name))
        .collect::<Vec<_>>()
        .join(separator)
}

/// The declaration text from the start of the function to the start of its body.
fn signature(function: Node<'_>, body: Node<'_>, source: &[u8]) -> String {
    let range = function.start_byte()..body.start_byte().max(function.start_byte());
    let text = String::from_utf8_lossy(source.get(range).unwrap_or_default());
    let collapsed = collapse_whitespace(&text);
    if collapsed.chars().count() <= MAX_SIGNATURE_CHARS {
        return collapsed;
    }
    let mut cut: String = collapsed.chars().take(MAX_SIGNATURE_CHARS).collect();
    cut.push('…');
    cut
}

/// Hashes the normalized token stream of a body and counts its tokens.
///
/// Comments (and whatever [`LanguageExtractor::is_ignorable`] says) are skipped, and so
/// are nested functions: editing an inner function must not count as editing the outer
/// one. Every other node contributes its kind on entry and a close marker on exit, and
/// every leaf its exact text, so layout is irrelevant while structure and content are not.
fn hash_body(extractor: &dyn LanguageExtractor, body: Node<'_>, source: &[u8]) -> (BodyHash, u32) {
    let function_kinds = extractor.function_kinds();
    let mut hasher = Xxh3::new();
    let mut tokens = 0_u32;
    let mut cursor = body.walk();

    'walk: loop {
        let node = cursor.node();
        let skipped = extractor.is_ignorable(node, source) || function_kinds.contains(&node.kind());
        if !skipped {
            if node.child_count() == 0 {
                let text = source.get(node.byte_range()).unwrap_or_default();
                hasher.update(text);
                hasher.update(&[TOKEN_END]);
                if !text.is_empty() {
                    tokens = tokens.saturating_add(1);
                }
            } else {
                hasher.update(node.kind().as_bytes());
                hasher.update(&[NODE_OPEN]);
                if cursor.goto_first_child() {
                    continue 'walk;
                }
            }
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
            hasher.update(&[NODE_CLOSE]);
        }
    }
    (BodyHash::from_raw(hasher.digest128()), tokens)
}
