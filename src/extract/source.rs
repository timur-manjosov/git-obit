//! Turning raw blob bytes into text that tree-sitter can parse.

use std::borrow::Cow;

use encoding_rs::{Encoding, WINDOWS_1252};

/// How many leading bytes are searched for NUL, the same heuristic git uses to decide
/// whether a file is binary.
const BINARY_SNIFF_BYTES: usize = 8000;

/// The outcome of decoding a blob.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decoded<'a> {
    /// Valid UTF-8 text (possibly transcoded from another encoding).
    Text(Cow<'a, str>),
    /// The content is binary; there is nothing to parse.
    Binary,
}

/// Decodes `bytes` as text.
///
/// In order: a byte-order mark selects UTF-8 or UTF-16; otherwise NUL bytes mean binary;
/// otherwise valid UTF-8 is taken as is; otherwise the bytes are read as Windows-1252,
/// which is how legacy Latin-1 sources (old Java and Python files) are most likely to
/// have been written and which never fails.
pub(super) fn decode(bytes: &[u8]) -> Decoded<'_> {
    if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        let (text, _) = encoding.decode_without_bom_handling(&bytes[bom_len..]);
        return Decoded::Text(text);
    }
    let sniffed = &bytes[..bytes.len().min(BINARY_SNIFF_BYTES)];
    if sniffed.contains(&0) {
        return Decoded::Binary;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Decoded::Text(Cow::Borrowed(text));
    }
    let (text, _) = WINDOWS_1252.decode_without_bom_handling(bytes);
    Decoded::Text(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> String {
        match decode(bytes) {
            Decoded::Text(text) => text.into_owned(),
            Decoded::Binary => panic!("expected text"),
        }
    }

    #[test]
    fn utf8_passes_through_without_copying() {
        assert!(matches!(
            decode("fn größe() {}".as_bytes()),
            Decoded::Text(Cow::Borrowed("fn größe() {}"))
        ));
    }

    #[test]
    fn utf8_bom_is_stripped() {
        assert_eq!(text(b"\xef\xbb\xbffn a() {}"), "fn a() {}");
    }

    #[test]
    fn utf16_with_bom_is_transcoded() {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend("fn a() {}".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(text(&bytes), "fn a() {}");
    }

    #[test]
    fn nul_bytes_mean_binary() {
        assert_eq!(decode(b"MZ\x00\x01\x02 not source"), Decoded::Binary);
    }

    #[test]
    fn latin1_falls_back_to_windows_1252() {
        // "Grüße" in Latin-1: invalid as UTF-8.
        assert_eq!(text(b"// Gr\xfc\xdfe"), "// Grüße");
    }

    #[test]
    fn empty_input_is_empty_text() {
        assert_eq!(text(b""), "");
    }
}
