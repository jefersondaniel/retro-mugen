//! [`VictoryQuotes`]: what a character says when it wins a match.

use mugen_random::Random;
use mugen_text::{read_written_line_breaks, TextFile, TextSection, ValueSource};

/// How many quotes a character can have: `victory0` to `victory99`.
pub const QUOTE_COUNT: usize = 100;

/// The `[Quotes]` of a character's constants file, by number. The language's own section,
/// such as `[ja.Quotes]`, comes before the plain one.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VictoryQuotes {
    /// By number. Empty when the character has none.
    quotes: Vec<Option<String>>,
}

impl VictoryQuotes {
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let Some(section) = text.localized_section("Quotes", language) else {
            return Self::default();
        };
        let quotes: Vec<Option<String>> = (0..QUOTE_COUNT)
            .map(|number| read_quote(section, &format!("victory{number}")))
            .collect();
        if quotes.iter().all(Option::is_none) {
            return Self::default();
        }
        Self { quotes }
    }

    pub fn is_empty(&self) -> bool {
        self.quotes.is_empty()
    }

    /// The quote said when `VictoryQuote` chose `chosen`. An index from 0 to 99 is valid, and
    /// gives its quote, which is empty when the character has none there. Any other index draws
    /// one of its quotes at random, `None` when it has none. Follows Ikemen-GO.
    pub fn choose(&self, chosen: i32, random: &mut Random) -> Option<&str> {
        match usize::try_from(chosen).ok().filter(|&index| index < QUOTE_COUNT) {
            Some(index) => Some(self.quote(index).unwrap_or_default()),
            None => self.drawn(random),
        }
    }

    /// The quote at `index`, when it has one.
    fn quote(&self, index: usize) -> Option<&str> {
        self.quotes.get(index)?.as_deref()
    }

    /// One of its quotes, drawn at random among them counted from `victory0` up, or `None`,
    /// drawing nothing, when it has none. Follows Ikemen-GO.
    fn drawn(&self, random: &mut Random) -> Option<&str> {
        let last = self.quotes.iter().flatten().count().checked_sub(1)?;
        let place = usize::try_from(random.new_int(0, i32::try_from(last).ok()?)).ok()?;
        self.quotes.iter().flatten().nth(place).map(String::as_str)
    }
}

/// The quote written for `key`, when there is one: the value without the double quotes around
/// it, as written but for a written `\n`, which breaks the line there. A key written with nothing,
/// or with an empty pair of quotes, is no quote. Follows Ikemen-GO, which also breaks a line at a
/// written `\n`, and M.U.G.E.N 1.0, whose quotes break there:
/// https://mugenguild.com/forum/topics/carriage-returnline-feednew-line-mugen-1-0-victory-quotes-133499.msg1417217.html#msg1417217
/// and
/// https://web.archive.org/web/20150101025611/http://elecbyte.com/forum/index.php?action=printpage;topic=230.0
/// Nothing shows that other escapes, such as a tab, work in a quote, so they stay as written.
fn read_quote(section: &TextSection, key: &str) -> Option<String> {
    section
        .raw(key)
        .filter(|quote| !quote.is_empty())
        .map(|quote| read_written_line_breaks(quote).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONSTANTS: &str = "[Quotes]\nvictory0 = \"Zero\"\nvictory2 = \"Two\"\n[ja.Quotes]\nvictory1 = \"Ichi\"\n";

    #[test]
    fn the_chosen_quote_else_a_random_one() {
        let quotes = VictoryQuotes::from_text(&TextFile::parse(CONSTANTS), mugen_text::NO_LANGUAGE);
        let mut random = Random::new(1);
        assert_eq!(quotes.choose(2, &mut random), Some("Two"));
        assert_eq!(quotes.choose(1, &mut random), Some(""), "a valid index without a quote");
        assert_eq!(quotes.choose(99, &mut random), Some(""));
        assert_eq!(random, Random::new(1), "a valid index draws nothing");
        for seed in 1..20 {
            for invalid in [-1, 100] {
                let mut expected = Random::new(seed);
                let place = expected.new_int(0, 1) as usize;
                let mut random = Random::new(seed);
                assert_eq!(
                    quotes.choose(invalid, &mut random),
                    Some(["Zero", "Two"][place]),
                    "counted from victory0 up"
                );
                assert_eq!(random, expected, "one draw");
            }
        }
    }

    #[test]
    fn a_quote_is_read_between_its_quotes_with_its_written_line_breaks() {
        let quotes = VictoryQuotes::from_text(
            &TextFile::parse("[Quotes]\nvictory0 = \"One\\ntwo\"\nvictory1 =\nvictory2 = \"\"\nvictory3 = Plain\nvictory4 = \"Tab\\there\"\n"),
            mugen_text::NO_LANGUAGE,
        );
        let mut random = Random::new(1);
        assert_eq!(
            quotes.choose(0, &mut random),
            Some("One\ntwo"),
            "a written line break breaks the line"
        );
        assert_eq!(quotes.choose(4, &mut random), Some("Tab\\there"), "other escapes stay");
        assert_eq!(quotes.choose(3, &mut random), Some("Plain"));
        for seed in 1..20 {
            let drawn = quotes.choose(-1, &mut Random::new(seed));
            assert!(
                matches!(drawn, Some("One\ntwo" | "Plain" | "Tab\\there")),
                "an empty value is no quote: {drawn:?}"
            );
        }
    }

    #[test]
    fn the_language_comes_first_and_none_is_none() {
        let japanese = VictoryQuotes::from_text(&TextFile::parse(CONSTANTS), "ja");
        assert_eq!(japanese.choose(-1, &mut Random::new(1)), Some("Ichi"));
        let none = VictoryQuotes::from_text(&TextFile::parse("[Data]\nlife = 1000\n"), "en");
        assert!(none.is_empty());
        assert_eq!(none.choose(-1, &mut Random::new(1)), None);
    }
}
