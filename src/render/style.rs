use anstyle::{AnsiColor, Effects, Style};

/// What a piece of text is *for*; the palette decides how it looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Ordinary text.
    Plain,
    /// Horizontal rules and frames.
    Rule,
    /// The line above a name ("IN LOVING MEMORY OF").
    Banner,
    /// A name.
    Title,
    /// Secondary information next to a name.
    Subtitle,
    /// Labels in the facts block.
    Label,
    /// Quiet text.
    Dim,
    /// Words spoken at the end.
    Emphasis,
    /// Good news (births, living).
    Good,
    /// Bad news (deaths).
    Bad,
    /// Grass.
    Grass,
    /// Flowers on a grave.
    Flower,
    /// The body of a headstone.
    Stone,
    /// Lettering on a headstone.
    StoneText,
    /// The moon.
    Moon,
    /// Stars.
    Star,
    /// A hand emerging from disturbed earth.
    Hand,
}

/// Turns tones into escape sequences, or into nothing at all.
///
/// Whether colour is wanted is decided once, by the caller (flags, `NO_COLOR`, whether
/// stdout is a terminal); renderers just paint through this.
#[derive(Clone, Copy, Debug)]
pub struct Styles {
    colored: bool,
}

impl Styles {
    /// Emits text unchanged.
    #[must_use]
    pub const fn plain() -> Self {
        Self { colored: false }
    }

    /// Emits ANSI escape sequences.
    #[must_use]
    pub const fn colored() -> Self {
        Self { colored: true }
    }

    /// Whether this palette emits escape sequences.
    #[must_use]
    pub const fn is_colored(self) -> bool {
        self.colored
    }

    /// Paints `text` in `tone`.
    #[must_use]
    pub fn paint(self, tone: Tone, text: &str) -> String {
        if !self.colored || text.is_empty() {
            return text.to_owned();
        }
        let style = style_of(tone);
        format!("{style}{text}{style:#}")
    }
}

fn style_of(tone: Tone) -> Style {
    let fg = |color: AnsiColor| Style::new().fg_color(Some(color.into()));
    match tone {
        Tone::Plain => Style::new(),
        Tone::Rule | Tone::Dim | Tone::Subtitle => Style::new().effects(Effects::DIMMED),
        Tone::Banner => Style::new().effects(Effects::DIMMED | Effects::ITALIC),
        Tone::Title | Tone::Label => Style::new().effects(Effects::BOLD),
        Tone::Emphasis => Style::new().effects(Effects::ITALIC),
        Tone::Good => fg(AnsiColor::Green),
        Tone::Bad => fg(AnsiColor::Red),
        Tone::Grass => fg(AnsiColor::Green).effects(Effects::DIMMED),
        Tone::Flower => fg(AnsiColor::Magenta).effects(Effects::BOLD),
        Tone::Stone => fg(AnsiColor::White),
        Tone::StoneText => fg(AnsiColor::BrightWhite).effects(Effects::BOLD),
        Tone::Moon => fg(AnsiColor::BrightYellow).effects(Effects::BOLD),
        Tone::Star => fg(AnsiColor::Yellow).effects(Effects::DIMMED),
        Tone::Hand => fg(AnsiColor::Magenta),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_styles_emit_nothing_extra() {
        assert_eq!(Styles::plain().paint(Tone::Title, "name"), "name");
        assert!(!Styles::plain().is_colored());
    }

    #[test]
    fn colored_styles_wrap_text_in_escape_sequences_and_reset() {
        let painted = Styles::colored().paint(Tone::Title, "name");
        assert!(painted.starts_with("\u{1b}["));
        assert!(painted.ends_with("\u{1b}[0m"));
        assert!(painted.contains("name"));
    }

    #[test]
    fn empty_text_is_never_wrapped() {
        assert_eq!(Styles::colored().paint(Tone::Bad, ""), "");
    }
}
