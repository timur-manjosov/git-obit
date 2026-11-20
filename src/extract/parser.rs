//! Running tree-sitter, with one reusable parser per thread and a wall-clock deadline.

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use tree_sitter::{ParseOptions, ParseState, Parser, Tree};

use super::{ExtractError, Language, LanguageExtractor};

/// A single parse may take at most this long. Real source files parse in milliseconds;
/// the deadline exists for adversarial or machine-generated input.
const MAX_PARSE_DURATION: Duration = Duration::from_secs(3);

thread_local! {
    // Parsers are not free to create and are not `Sync`, so every worker thread keeps its
    // own, one per language.
    static PARSERS: RefCell<HashMap<Language, Parser>> = RefCell::new(HashMap::new());
}

/// Parses `source`; `Ok(None)` means the deadline was hit and the parse was abandoned.
pub(super) fn parse(
    extractor: &dyn LanguageExtractor,
    source: &[u8],
) -> Result<Option<Tree>, ExtractError> {
    PARSERS.with_borrow_mut(|parsers| {
        let language = extractor.language();
        let parser = match parsers.entry(language) {
            Entry::Occupied(slot) => slot.into_mut(),
            Entry::Vacant(slot) => {
                let mut parser = Parser::new();
                parser
                    .set_language(&extractor.grammar())
                    .map_err(|source| ExtractError::IncompatibleGrammar { language, source })?;
                slot.insert(parser)
            }
        };

        let deadline = Instant::now() + MAX_PARSE_DURATION;
        let mut check_deadline = |_: &ParseState| {
            if Instant::now() >= deadline {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let tree = parser.parse_with_options(
            &mut |offset, _| source.get(offset..).unwrap_or_default(),
            None,
            Some(ParseOptions::new().progress_callback(&mut check_deadline)),
        );
        if tree.is_none() {
            // An abandoned parse leaves the parser mid-flight; start the next one clean.
            parser.reset();
        }
        Ok(tree)
    })
}
