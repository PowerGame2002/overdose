//! The language of the overlay's cards: English, or Hungarian when the
//! launcher asks for it with `LARP_OVERLAY_LANG` (its own language, `hu`).
//! Only the cards are translated; the classic grid stays English.
//!
//! Text is looked up by the exact English the code shows ([`tr`]); text
//! that is not in the table stays English. A value ([`value`]) also gets a
//! decimal comma and its known words translated.

mod hu;

use std::collections::HashMap;
use std::sync::OnceLock;

/// Whether the cards are in Hungarian.
pub fn hungarian() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let lang = std::env::var("LARP_OVERLAY_LANG").unwrap_or_default();
        let on = is_hungarian(&lang);
        tracing::info!(lang = %lang, hungarian = on, "overlay: card language (LARP_OVERLAY_LANG)");
        on
    })
}

fn is_hungarian(lang: &str) -> bool {
    let lang = lang.trim();
    lang.eq_ignore_ascii_case("hu") || lang.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("hu-"))
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| hu::PAIRS.iter().copied().collect())
}

/// `en` in the cards' language.
pub fn tr(en: &str) -> &str {
    if hungarian() { lookup(en) } else { en }
}

fn lookup(en: &str) -> &str {
    table().get(en).copied().unwrap_or(en)
}

/// Whether the table has Hungarian for `en` (for tests of the callers' text).
pub fn has_hungarian(en: &str) -> bool {
    table().contains_key(en)
}

/// `en` in the cards' language, owned.
pub fn tr_owned(en: &str) -> String {
    tr(en).to_owned()
}

/// A setting's value as the cards show it: in Hungarian its words
/// translated (`default (0.2)` too) and its decimal point a comma.
pub fn value(text: &str) -> String {
    if hungarian() { value_hu(text) } else { text.to_owned() }
}

fn value_hu(text: &str) -> String {
    // `word (inner)`: both parts on their own.
    if let Some(open) = text.find(" (")
        && text.ends_with(')')
    {
        let (word, inner) = (&text[..open], &text[open + 2..text.len() - 1]);
        return format!("{} ({})", value_hu(word), value_hu(inner));
    }
    if let Some(deg) = text.strip_suffix(" deg") {
        return format!("{} fok", decimal(deg));
    }
    let word = lookup(text);
    if word != text {
        return word.to_owned();
    }
    decimal(text)
}

/// A number's decimal point as a comma when the cards are in Hungarian
/// (only between two digits: `1.0.2.1` stays, as does `1920x1080`).
pub fn number(text: &str) -> String {
    if hungarian() { decimal(text) } else { text.to_owned() }
}

fn decimal(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let points = chars.iter().filter(|&&c| c == '.').count();
    if points != 1 {
        return text.to_owned();
    }
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let digit = |j: Option<usize>| j.and_then(|j| chars.get(j)).is_some_and(char::is_ascii_digit);
            if c == '.' && digit(i.checked_sub(1)) && digit(Some(i + 1)) { ',' } else { c }
        })
        .collect()
}

/// "Takes effect at the next start (why)." in the cards' language.
pub fn takes_effect_next_start(why: &str) -> String {
    if hungarian() {
        format!("A következő indításkor lép életbe ({}).", lookup(why))
    } else {
        format!("Takes effect at the next start ({why}).")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_is_hungarian_for_hu_alone() {
        for (lang, on) in [("hu", true), ("HU", true), ("hu-HU", true), (" hu ", true), ("", false), ("en", false), ("hun", false), ("ru", false)] {
            assert_eq!(is_hungarian(lang), on, "{lang:?}");
        }
    }

    #[test]
    fn values_get_their_words_and_a_decimal_comma() {
        assert_eq!(value_hu("0.2"), "0,2");
        assert_eq!(value_hu("1920x1080"), "1920x1080");
        assert_eq!(value_hu("1.0.2.1"), "1.0.2.1");
        assert_eq!(value_hu("quality"), "minőség");
        assert_eq!(value_hu("default (0.67)"), "alapérték (0,67)");
        assert_eq!(value_hu("default (DLSS where the card has it, else FSR)"), "alapérték (DLSS, ha a kártya tudja, különben FSR)");
        assert_eq!(value_hu("90 deg"), "90 fok");
        assert_eq!(value_hu("title (15)"), "játék (15)");
        assert_eq!(value_hu("dlss"), "dlss");
    }

    #[test]
    fn the_table_has_one_row_per_text_and_no_dash() {
        let mut seen = std::collections::HashSet::new();
        for (en, hu) in hu::PAIRS {
            assert!(seen.insert(en), "{en:?} twice");
            assert!(!hu.contains('\u{2014}'), "{hu:?}");
            assert!(!hu.is_empty(), "{en:?}");
        }
    }
}
