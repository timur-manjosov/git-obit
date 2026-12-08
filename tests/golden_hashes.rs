//! Body hashes feed the obituary seed ("same death, same obituary") and the persistent
//! parse cache, so their exact values are part of the contract: a refactoring of the walker
//! must not change a single one. These values were produced by git-obit 0.1.0.

#![allow(
    clippy::unwrap_used,
    clippy::unreadable_literal,
    clippy::needless_raw_string_hashes
)]

use git_obit::extract::{Language, extract};

const SAMPLES: &[(Language, &str)] = &[
    (
        Language::Rust,
        r#"
/// Doc comment.
pub fn parse(input: &str) -> Option<u32> {
    // a comment that must not count
    let trimmed = input.trim(); /* nor this */
    fn helper(x: u32) -> u32 { x + 1 }
    trimmed.parse().ok().map(helper)
}

impl Config {
    fn load(path: &Path) -> Self {
        let text = "a string with   spaces";
        Self { text: text.to_owned(), path: path.into() }
    }
}
"#,
    ),
    (
        Language::Python,
        r#"
def parse(value):
    """Docstring that must not count."""
    # comment
    result = [x * 2 for x in value if x]; return result

class Loader:
    def load(self, path):
        def inner():
            return open(path).read()
        return inner()
"#,
    ),
    (
        Language::Go,
        r#"
package main

// Parse parses.
func Parse(s string) (int, error) {
	// comment
	n, err := strconv.Atoi(s); if err != nil { return 0, err }
	return n, nil
}

func (c *Config) Load(path string) error {
	f := func() error { return nil }
	return f()
}
"#,
    ),
    (
        Language::Java,
        r#"
class Config {
    /** Javadoc. */
    public int parse(String s) {
        // comment
        return Integer.parseInt(s.trim());
    }

    Config(String path) {
        Runnable r = () -> System.out.println(path);
        r.run();
    }
}
"#,
    ),
];

fn hashes() -> Vec<(String, u128, u32)> {
    let mut all = Vec::new();
    for (language, source) in SAMPLES {
        let parsed = extract(*language, source.as_bytes()).unwrap();
        for function in parsed.functions {
            all.push((
                format!("{}:{}", language.slug(), function.qualified_name),
                function.body_hash.as_u128(),
                function.body_tokens,
            ));
        }
    }
    all
}

#[test]
fn body_hashes_never_change() {
    let actual = hashes();
    let expected: &[(&str, u128, u32)] = &[
        ("rust:parse", 0xbd30d5628d5249edb8d7475f83f44c39, 25),
        ("rust:parse::helper", 0x3a8e35cb151e0133905c2cf5c7cae371, 5),
        ("rust:Config::load", 0xf775c768b7427bddd61c54baa2e95f5c, 27),
        ("python:parse", 0xe027c0c63785dc706e648732a0e4e2cf, 15),
        ("python:Loader.load", 0xe1f339eaa776f2b4c298a59a65a9fd79, 4),
        (
            "python:Loader.load.inner",
            0xb6f37eeb1478d9b34ca4dfdcb8dcba5a,
            9,
        ),
        ("go:Parse", 0xfb960dd75074bba1498ed70f6ebcaad3, 26),
        ("go:Config.Load", 0x5ad667f2af7daaf5eddcf6a8e35146da, 16),
        ("java:Config.parse", 0x950dad9e6bbf17c84419a50c7a12da54, 14),
        ("java:Config.Config", 0x1611d2ec57039c9d2f8215a78feb5e6f, 23),
    ];
    let actual: Vec<(&str, u128, u32)> = actual
        .iter()
        .map(|(name, hash, tokens)| (name.as_str(), *hash, *tokens))
        .collect();
    assert_eq!(actual, expected);
}
