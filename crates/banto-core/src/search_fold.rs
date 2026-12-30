//! Folding of spelling variants for search (Issue #1357,
//! `docs/design/search-normalization-design.md` §3).
//!
//! [`fold`] is applied to both sides of a comparison, the search term and the
//! stored value, so that half-width / full-width, upper / lower case and
//! hiragana / katakana spellings find each other. A caller that builds a `LIKE`
//! pattern **folds first and escapes `%`, `_` and `\` afterwards**: folding
//! turns the full-width `％`, `＿` and `＼` into those three characters.
//!
//! The rules (everything else is left as it is; this is **not** NFKC):
//!
//! - Full-width ASCII `U+FF01..=U+FF5E` becomes ASCII, the ideographic space
//!   `U+3000` a space. Runs of spaces are not collapsed.
//! - Half-width kana and punctuation `U+FF61..=U+FF9D` become full-width
//!   (`｡｢｣､･ｰ` become `。「」、・ー`).
//! - The half-width (han)dakuten `ﾞ` `ﾟ` become the combining `U+3099` /
//!   `U+309A`, wherever they stand.
//! - A combining mark right after a kana that has a precomposed form joins it
//!   (`カ` + `U+3099` is `ガ`). Otherwise it stays as a character of its own:
//!   after a kana with no such form, after anything else, or alone. The spacing
//!   marks `゛` `゜` are not touched.
//! - Hiragana `U+3041..=U+3096` and `ゝゞ` become katakana.
//! - ASCII `A`-`Z`, including those that came from the full-width letters, are
//!   lowercased. **No other letter changes case** (`É` and `é`, `Σ` and `σ`
//!   stay different): PostgreSQL's `lower` follows the database locale, and
//!   every implementation has to give the same answer.
//!
//! The rules are two steps, in this order: every character is mapped on its own
//! (width, the two spellings of each mark, kana, ASCII case), and then each
//! mapped kana directly followed by a mark it composes with becomes one
//! character. A composed character never composes again, so a single left to
//! right pass and PostgreSQL's `translate` followed by one `replace` per pair,
//! in any order, give the same result. No mark is ever dropped.
//!
//! The same answers are expected from the SQLite function, the PostgreSQL
//! expression and the TypeScript function that follow; the cases they share are
//! `testdata/search-fold-parity.json`.

/// The full-width forms of `U+FF61..=U+FF9D`, in code point order.
const HALF_KANA: &str =
    "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン";

/// Katakana that compose with `U+3099`, and the composed forms, in the same order.
const VOICED_FROM: &str = "カキクケコサシスセソタチツテトハヒフヘホウワヰヱヲヽ";
const VOICED_TO: &str = "ガギグゲゴザジズゼゾダヂヅデドバビブベボヴヷヸヹヺヾ";

/// The same for `U+309A`.
const SEMI_VOICED_FROM: &str = "ハヒフヘホ";
const SEMI_VOICED_TO: &str = "パピプペポ";

const DAKUTEN: char = '\u{3099}';
const HANDAKUTEN: char = '\u{309A}';

/// Folds `text` as described in the [module documentation](self). Folding a
/// folded string changes nothing.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match map_width_and_kana(c) {
            DAKUTEN => push_mark(&mut out, DAKUTEN, VOICED_FROM, VOICED_TO),
            HANDAKUTEN => push_mark(&mut out, HANDAKUTEN, SEMI_VOICED_FROM, SEMI_VOICED_TO),
            mapped => out.push(mapped),
        }
    }
    out
}

/// The one-to-one part of the rules.
fn map_width_and_kana(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => shifted(c, -0xFEE0).to_ascii_lowercase(),
        '\u{3000}' => ' ',
        '\u{FF61}'..='\u{FF9D}' => HALF_KANA.chars().nth(c as usize - 0xFF61).unwrap_or(c),
        '\u{FF9E}' => DAKUTEN,
        '\u{FF9F}' => HANDAKUTEN,
        '\u{3041}'..='\u{3096}' | '\u{309D}' | '\u{309E}' => shifted(c, 0x60),
        _ => c.to_ascii_lowercase(),
    }
}

/// `c` moved by `offset` code points (`c` itself if that is not a character).
fn shifted(c: char, offset: i32) -> char {
    (c as u32)
        .checked_add_signed(offset)
        .and_then(char::from_u32)
        .unwrap_or(c)
}

/// Joins `mark` to the last character of `out` when `from` has it, and appends
/// the mark as it is otherwise.
fn push_mark(out: &mut String, mark: char, from: &str, to: &str) {
    let composed = out.chars().next_back().and_then(|last| {
        let index = from.chars().position(|base| base == last)?;
        to.chars().nth(index)
    });
    match composed {
        Some(composed) => {
            out.pop();
            out.push(composed);
        }
        None => out.push(mark),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../testdata/search-fold-parity.json"))
            .expect("search-fold-parity.json")
    }

    fn list<'a>(fixture: &'a Value, key: &str) -> &'a [Value] {
        let list = fixture[key].as_array().expect(key);
        assert!(!list.is_empty(), "{key} lost its cases");
        list
    }

    fn text<'a>(case: &'a Value, key: &str) -> &'a str {
        case[key]
            .as_str()
            .unwrap_or_else(|| panic!("{key} of {case}"))
    }

    #[test]
    fn folds_the_shared_fixture() {
        let fixture = fixture();
        for case in list(&fixture, "cases") {
            let folded = fold(text(case, "input"));
            assert_eq!(folded, text(case, "folded"), "{case}");
            assert_eq!(fold(&folded), folded, "not idempotent: {case}");
        }
    }

    #[test]
    fn matches_the_contract_table() {
        for case in list(&fixture(), "matches") {
            let found = fold(text(case, "value")).contains(&fold(text(case, "query")));
            assert_eq!(found, case["match"].as_bool().expect("match"), "{case}");
        }
    }

    #[test]
    fn folds_every_full_width_ascii_character() {
        for (wide, narrow) in ('\u{FF01}'..='\u{FF5E}').zip('!'..='~') {
            let expected = narrow.to_ascii_lowercase().to_string();
            assert_eq!(fold(&wide.to_string()), expected, "{wide}");
            assert_eq!(fold(&narrow.to_string()), expected, "{narrow}");
        }
    }

    #[test]
    fn folds_every_hiragana_to_its_katakana() {
        // Hiragana and katakana are laid out 0x60 apart; `ゝ` `ゞ` likewise.
        let hiragana = ('\u{3041}'..='\u{3096}').chain(['\u{309D}', '\u{309E}']);
        let katakana = ('\u{30A1}'..='\u{30F6}').chain(['\u{30FD}', '\u{30FE}']);
        for (from, to) in hiragana.zip(katakana) {
            assert_eq!(fold(&from.to_string()), to.to_string(), "{from}");
            assert_eq!(fold(&to.to_string()), to.to_string(), "{to}");
        }
    }

    /// The shape of the PostgreSQL expression: `translate`, then `replace`.
    fn translate_then_replace(text: &str, reversed: bool) -> String {
        let mut pairs: Vec<(String, String)> = [
            (DAKUTEN, VOICED_FROM, VOICED_TO),
            (HANDAKUTEN, SEMI_VOICED_FROM, SEMI_VOICED_TO),
        ]
        .into_iter()
        .flat_map(|(mark, from, to)| {
            from.chars()
                .zip(to.chars())
                .map(move |(base, composed)| (format!("{base}{mark}"), composed.to_string()))
        })
        .collect();
        if reversed {
            pairs.reverse();
        }
        pairs.iter().fold(
            text.chars().map(map_width_and_kana).collect(),
            |text: String, (from, to)| text.replace(from, to),
        )
    }

    #[test]
    fn translate_then_replace_gives_the_same_answer() {
        // Every run of up to four of: bases, composed forms and each mark.
        let alphabet = [
            "ハ", "ﾊ", "は", "パ", "ヽ", "ゝ", "ア", "a", " ", "\u{3099}", "\u{309A}", "ﾞ", "ﾟ",
        ];
        let mut texts = vec![String::new()];
        for _ in 0..4 {
            texts = texts
                .iter()
                .flat_map(|head| alphabet.iter().map(move |tail| format!("{head}{tail}")))
                .collect();
            for text in &texts {
                let folded = fold(text);
                assert_eq!(translate_then_replace(text, false), folded, "{text:?}");
                assert_eq!(translate_then_replace(text, true), folded, "{text:?}");
                assert_eq!(fold(&folded), folded, "{text:?}");
            }
        }
    }

    #[test]
    fn folding_twice_changes_nothing() {
        // Every character, alone and followed by each mark.
        for c in '\0'..=char::MAX {
            for mark in ["", "\u{3099}", "\u{309A}"] {
                let once = fold(&format!("{c}{mark}"));
                assert_eq!(fold(&once), once, "U+{:04X} {mark:?}", c as u32);
            }
        }
    }

    #[test]
    fn the_tables_line_up() {
        assert_eq!(HALF_KANA.chars().count(), 0xFF9D - 0xFF61 + 1);
        assert_eq!(VOICED_FROM.chars().count(), VOICED_TO.chars().count());
        assert_eq!(
            SEMI_VOICED_FROM.chars().count(),
            SEMI_VOICED_TO.chars().count()
        );
    }
}
