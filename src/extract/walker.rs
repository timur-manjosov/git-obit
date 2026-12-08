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

/// What the walk found.
pub(super) struct Extraction {
    pub(super) functions: Vec<Function>,
    /// Whether an error node sits *outside* every extracted function, where a function
    /// declaration could have been swallowed by tree-sitter's error recovery. Errors
    /// inside function bodies (Rust 2015's `try!`, say) leave the function list intact.
    pub(super) structural_damage: bool,
}

/// What entering a node pushed, so leaving it can undo exactly that.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Frame {
    /// Nothing to undo.
    Transparent,
    /// A named scope was pushed.
    Scope,
    /// A function's name was pushed as a scope and we are now inside its extent.
    Function,
}

#[derive(Default)]
struct WalkState {
    scopes: Vec<String>,
    functions: Vec<Function>,
    /// How many extracted functions enclose the current node.
    function_depth: usize,
    structural_damage: bool,
}

impl WalkState {
    fn leave(&mut self, frame: Frame) {
        match frame {
            Frame::Transparent => {}
            Frame::Scope => {
                self.scopes.pop();
            }
            Frame::Function => {
                self.scopes.pop();
                self.function_depth = self.function_depth.saturating_sub(1);
            }
        }
    }

    fn note_error_node(&mut self, node: Node<'_>) {
        if self.function_depth == 0 && (node.is_error() || node.is_missing()) {
            self.structural_damage = true;
        }
    }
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
) -> Extraction {
    let mut state = WalkState::default();
    // One entry per ancestor currently open, to undo what entering it pushed.
    let mut open_frames: Vec<Frame> = Vec::new();
    let mut cursor = root.walk();

    'walk: loop {
        let node = cursor.node();
        let (frame, descend) = visit(extractor, node, source, &mut state);

        if descend && cursor.goto_first_child() {
            open_frames.push(frame);
            continue 'walk;
        }
        state.leave(frame);
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
            if let Some(frame) = open_frames.pop() {
                state.leave(frame);
            }
        }
    }
    Extraction {
        functions: state.functions,
        structural_damage: state.structural_damage,
    }
}

/// Looks at one node. Returns what was pushed and whether to descend.
fn visit(
    extractor: &dyn LanguageExtractor,
    node: Node<'_>,
    source: &[u8],
    state: &mut WalkState,
) -> (Frame, bool) {
    state.note_error_node(node);
    match extractor.classify(node, source) {
        NodeRole::Function(found) => {
            let descend = extractor.tracks_nested_functions();
            let name = found.name.clone();
            let function = build_function(extractor, node, found, &state.scopes, source);
            state.functions.push(function);
            if descend {
                state.scopes.push(name);
                state.function_depth += 1;
                (Frame::Function, true)
            } else {
                (Frame::Transparent, false)
            }
        }
        NodeRole::Scope(name) => {
            state.scopes.push(name);
            (Frame::Scope, true)
        }
        NodeRole::Other => (Frame::Transparent, true),
        NodeRole::Skip => {
            // Pruned subtrees are not walked, so ask them about errors directly.
            if state.function_depth == 0 && node.has_error() {
                state.structural_damage = true;
            }
            (Frame::Transparent, false)
        }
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
    (BodyHash::from_u128(hasher.digest128()), tokens)
}
