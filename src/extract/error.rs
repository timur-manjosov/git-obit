use super::Language;

/// Failures of the extraction layer.
///
/// Bad *input* (binary files, syntax errors, huge files) is not an error: it is reported
/// through [`ParseQuality`](super::ParseQuality). This type only covers a broken setup.
#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    /// The grammar was built against a different tree-sitter ABI than the linked runtime.
    #[error("the {language} grammar is incompatible with the tree-sitter runtime")]
    IncompatibleGrammar {
        /// The language whose grammar was rejected.
        language: Language,
        /// What tree-sitter said.
        #[source]
        source: tree_sitter::LanguageError,
    },
}
