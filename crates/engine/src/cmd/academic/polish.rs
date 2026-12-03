// SPDX-License-Identifier: MIT OR Apache-2.0
//! `academic.polish`: the typographic details a printed text gets right and a typed one does not.
//!
//! Straight quotes become the language's quotation marks (« » in Spanish, “ ” in English, „ “ in
//! German), `...` becomes an ellipsis, double spaces and spaces before punctuation go, `--` and a
//! spaced hyphen become dashes, page ranges get an en dash, and a number is tied to its unit and a
//! label to its number with a no-break space, so a line never ends between `5` and `kg` or
//! `Figura` and `3`.
//!
//! The finders work on a paragraph's text and return edits (a byte range and its replacement);
//! nothing here knows about the document, so each rule is tested on plain strings. Applying the
//! edits keeps the formatting of the text they replace and never touches an object (a field, a
//! picture, an equation).

use crate::{CmdError, CmdResult, Session, p};
use letra_doc::StoryRef;
use letra_doc::para::OBJ;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The rules, in the order they are reported.
pub const RULES: [&str; 7] = ["quotes", "ellipsis", "spaces", "punctuation", "dashes", "ranges", "nbsp"];

const NBSP: char = '\u{00A0}';

/// One edit: replace `start..end` (bytes) with `to`.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub rule: &'static str,
    pub start: usize,
    pub end: usize,
    pub to: String,
}

/// The quotation marks of a language: (outer open, outer close, inner open, inner close).
fn quote_marks(lang: &str) -> [char; 4] {
    let base = lang.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    match base.as_str() {
        "es" | "ca" | "gl" | "fr" | "it" => ['«', '»', '“', '”'],
        "de" | "cs" | "sk" | "sl" | "hu" | "hr" | "bg" => ['„', '“', '‚', '‘'],
        _ => ['“', '”', '‘', '’'],
    }
}

/// French sets a space before `? ! : ;`, so the rule that removes it leaves that language alone.
fn spaces_before_marks(lang: &str) -> bool {
    lang.split(['-', '_']).next().is_some_and(|b| b.eq_ignore_ascii_case("fr"))
}

fn opens(prev: Option<char>) -> bool {
    prev.is_none_or(|c| c.is_whitespace() || "([{<\u{2014}\u{2013}\u{00AB}\u{201C}\u{2018}\u{201E}\u{201A}\u{00A0}".contains(c))
}

/// Straight double quotes in context become the language's marks, and a straight apostrophe
/// between letters (or closing a plural possessive) becomes ’. A mark after a digit with no
/// letter after it is an inch or second sign and stays.
fn quotes(chars: &[(usize, char)], lang: &str, out: &mut Vec<Fix>) {
    let marks = quote_marks(lang);
    let mut depth = 0usize;
    for (i, &(at, c)) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|k| chars.get(k)).map(|x| x.1);
        let next = chars.get(i + 1).map(|x| x.1);
        match c {
            '"' => {
                if prev.is_some_and(|c| c.is_ascii_digit()) && !next.is_some_and(char::is_alphabetic) {
                    continue;
                }
                let to = if opens(prev) {
                    let m = if depth == 0 { marks[0] } else { marks[2] };
                    depth += 1;
                    m
                } else {
                    depth = depth.saturating_sub(1);
                    if depth == 0 { marks[1] } else { marks[3] }
                };
                out.push(Fix { rule: "quotes", start: at, end: at + 1, to: to.to_string() });
            }
            '\'' => {
                let after_letter = prev.is_some_and(char::is_alphabetic);
                let before_letter = next.is_some_and(char::is_alphabetic);
                // l'any, don't: an apostrophe. A single quote around words is left alone: single
                // quotes nest, and half a pair curled would look worse than none.
                if after_letter && before_letter {
                    out.push(Fix { rule: "quotes", start: at, end: at + 1, to: "\u{2019}".into() });
                }
            }
            _ => {}
        }
    }
}

/// Three dots, no more, are an ellipsis.
fn ellipsis(chars: &[(usize, char)], out: &mut Vec<Fix>) {
    let mut i = 0;
    while i < chars.len() {
        let run = chars.iter().skip(i).take_while(|x| x.1 == '.').count();
        if run == 3
            && let (Some(a), Some(b)) = (chars.get(i), chars.get(i + 2))
        {
            out.push(Fix { rule: "ellipsis", start: a.0, end: b.0 + 1, to: "\u{2026}".into() });
        }
        i += run.max(1);
    }
}

/// Runs of spaces and spaces at the end of the paragraph.
fn spaces(chars: &[(usize, char)], text_len: usize, out: &mut Vec<Fix>) {
    let mut i = 0;
    while i < chars.len() {
        if chars.get(i).is_some_and(|x| x.1 == ' ') {
            let run = chars.iter().skip(i).take_while(|x| x.1 == ' ').count();
            let (Some(first), last) = (chars.get(i), chars.get(i + run - 1)) else { break };
            let end = last.map_or(text_len, |l| l.0 + 1);
            let at_end = chars.get(i + run).is_none();
            let at_start = i == 0;
            if at_end && !at_start {
                out.push(Fix { rule: "spaces", start: first.0, end, to: String::new() });
            } else if run > 1 && !at_start {
                out.push(Fix { rule: "spaces", start: first.0 + 1, end, to: String::new() });
            }
            i += run;
        } else {
            i += 1;
        }
    }
}

/// A space before a comma, a full stop, a semicolon, a colon, a closing bracket or `! ?`.
fn punctuation(chars: &[(usize, char)], lang: &str, out: &mut Vec<Fix>) {
    let french = spaces_before_marks(lang);
    for (i, &(at, c)) in chars.iter().enumerate() {
        if c != ' ' {
            continue;
        }
        let (Some(prev), Some(next)) = (i.checked_sub(1).and_then(|k| chars.get(k)).map(|x| x.1), chars.get(i + 1).map(|x| x.1)) else { continue };
        let after = chars.get(i + 2).map(|x| x.1);
        let ends_word = after.is_none_or(|c| c.is_whitespace() || c == OBJ);
        let remove = match next {
            ',' | ')' | ']' | '}' => !prev.is_whitespace(),
            '.' => prev.is_alphanumeric() && ends_word,
            ';' | ':' | '!' | '?' => !french && prev.is_alphanumeric() && ends_word,
            _ => false,
        };
        if remove && !prev.is_whitespace() {
            out.push(Fix { rule: "punctuation", start: at, end: at + 1, to: String::new() });
        }
    }
}

/// `--` and `---`, and a hyphen with a space on each side, become dashes; a command line flag
/// (` --name`) stays.
fn dashes(chars: &[(usize, char)], out: &mut Vec<Fix>) {
    let mut i = 0;
    while i < chars.len() {
        let c = chars.get(i).map_or(' ', |x| x.1);
        if c != '-' {
            i += 1;
            continue;
        }
        let run = chars.iter().skip(i).take_while(|x| x.1 == '-').count();
        let prev = i.checked_sub(1).and_then(|k| chars.get(k)).map(|x| x.1);
        let next = chars.get(i + run).map(|x| x.1);
        let Some(&(at, _)) = chars.get(i) else { break };
        match run {
            2 | 3 => {
                let flag = prev.is_none_or(char::is_whitespace) && next.is_some_and(char::is_alphanumeric);
                let word =
                    prev.is_some_and(|c| c.is_alphanumeric() || c.is_whitespace()) && next.is_some_and(|c| c.is_alphanumeric() || c.is_whitespace());
                if !flag && word {
                    out.push(Fix { rule: "dashes", start: at, end: at + run, to: if run == 2 { "\u{2013}" } else { "\u{2014}" }.into() });
                }
            }
            1 if prev == Some(' ') && next == Some(' ') && i >= 2 && chars.get(i - 2).is_some_and(|x| !x.1.is_whitespace()) => {
                out.push(Fix { rule: "dashes", start: at, end: at + 1, to: "\u{2013}".into() });
            }
            _ => {}
        }
        i += run;
    }
}

/// Words that introduce a page range.
const PAGE_WORDS: &[&str] = &["p", "pp", "pág", "págs", "pag", "page", "pages", "página", "páginas"];

/// `pp. 10-12` → `pp. 10–12`.
fn ranges(chars: &[(usize, char)], out: &mut Vec<Fix>) {
    for (i, &(at, c)) in chars.iter().enumerate() {
        if c != '-' {
            continue;
        }
        let digit = |k: Option<usize>| k.and_then(|k| chars.get(k)).is_some_and(|x| x.1.is_ascii_digit());
        if !digit(i.checked_sub(1)) || !digit(Some(i + 1)) {
            continue;
        }
        // The number before the hyphen, then a space, then the word.
        let mut k = i;
        while k > 0 && chars.get(k - 1).is_some_and(|x| x.1.is_ascii_digit()) {
            k -= 1;
        }
        if k < 2 || chars.get(k - 1).map(|x| x.1) != Some(' ') {
            continue;
        }
        let mut w = k - 1;
        while w > 0 && chars.get(w - 1).is_some_and(|x| x.1.is_alphabetic() || x.1 == '.') {
            w -= 1;
        }
        let word: String = chars.iter().take(k - 1).skip(w).map(|x| x.1).collect::<String>().trim_end_matches('.').to_lowercase();
        // Not `10-12-2020`: a third number after the second means a date or an id.
        let mut e = i + 1;
        while chars.get(e).is_some_and(|x| x.1.is_ascii_digit()) {
            e += 1;
        }
        let joined = chars.get(e).is_some_and(|x| x.1 == '-') && chars.get(e + 1).is_some_and(|x| x.1.is_ascii_digit());
        if PAGE_WORDS.contains(&word.as_str()) && !joined {
            out.push(Fix { rule: "ranges", start: at, end: at + 1, to: "\u{2013}".into() });
        }
    }
}

/// Units a number is tied to.
const UNITS: &[&str] = &[
    "%", "‰", "°C", "°F", "°", "€", "$", "£", "kg", "mg", "µg", "g", "t", "km", "cm", "mm", "µm", "nm", "m", "m²", "m³", "ml", "mL", "l", "L", "ms",
    "s", "min", "h", "Hz", "kHz", "MHz", "GHz", "V", "mV", "kV", "A", "mA", "W", "kW", "MW", "J", "kJ", "N", "Pa", "kPa", "MPa", "mol", "dB", "KB",
    "MB", "GB",
];

/// Labels tied to the number after them.
const LABELS: &[&str] = &[
    "fig",
    "figura",
    "figure",
    "tabla",
    "table",
    "eq",
    "ec",
    "ecuación",
    "equation",
    "cap",
    "capítulo",
    "chapter",
    "sec",
    "sección",
    "section",
    "apartado",
    "anexo",
    "apéndice",
    "appendix",
    "ref",
    "p",
    "pp",
    "pág",
    "págs",
    "art",
    "artículo",
    "article",
    "pt",
    "no",
    "núm",
];

/// A space between a number and its unit, or between a label and its number, becomes a no-break
/// space.
fn nbsp(chars: &[(usize, char)], out: &mut Vec<Fix>) {
    for (i, &(at, c)) in chars.iter().enumerate() {
        if c != ' ' {
            continue;
        }
        let prev = i.checked_sub(1).and_then(|k| chars.get(k)).map(|x| x.1);
        let tied = if prev.is_some_and(|c| c.is_ascii_digit()) {
            // A unit: the longest one that fits and is not the start of a longer word.
            UNITS.iter().any(|u| {
                let n = u.chars().count();
                let word: String = chars.iter().skip(i + 1).take(n).map(|x| x.1).collect();
                word == *u && !chars.get(i + 1 + n).is_some_and(|x| x.1.is_alphanumeric())
            })
        } else if chars.get(i + 1).is_some_and(|x| x.1.is_ascii_digit()) {
            // A label: the word before the space, with its stop, standing on its own.
            let mut w = i;
            while w > 0 && chars.get(w - 1).is_some_and(|x| x.1.is_alphabetic() || x.1 == '.') {
                w -= 1;
            }
            let before_ok = w == 0 || chars.get(w - 1).is_some_and(|x| !x.1.is_alphanumeric());
            let word: String = chars.iter().take(i).skip(w).map(|x| x.1).collect::<String>().trim_end_matches('.').to_lowercase();
            before_ok && LABELS.contains(&word.as_str())
        } else {
            false
        };
        if tied {
            out.push(Fix { rule: "nbsp", start: at, end: at + 1, to: NBSP.to_string() });
        }
    }
}

/// Every edit the rules in `rules` find in `text`, in text order and not overlapping. `lang` is
/// the language of the text (`es-ES`).
pub fn fixes(text: &str, lang: &str, rules: &[&str]) -> Vec<Fix> {
    // The objects (fields, pictures) stand as U+FFFC and break every pattern around them.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut all = Vec::new();
    let on = |r: &str| rules.contains(&r);
    if on("quotes") {
        quotes(&chars, lang, &mut all);
    }
    if on("ellipsis") {
        ellipsis(&chars, &mut all);
    }
    if on("spaces") {
        spaces(&chars, text.len(), &mut all);
    }
    if on("punctuation") {
        punctuation(&chars, lang, &mut all);
    }
    if on("dashes") {
        dashes(&chars, &mut all);
    }
    if on("ranges") {
        ranges(&chars, &mut all);
    }
    if on("nbsp") {
        nbsp(&chars, &mut all);
    }
    all.sort_by_key(|f| (f.start, f.end));
    let mut kept: Vec<Fix> = Vec::with_capacity(all.len());
    for f in all {
        if kept.last().is_none_or(|l| f.start >= l.end) {
            kept.push(f);
        }
    }
    kept
}

/// Styles whose text is set as it is typed: code and verbatim blocks.
fn verbatim(style: Option<&str>) -> bool {
    style.is_some_and(|s| {
        let s = s.to_ascii_lowercase();
        s.contains("code") || s.contains("verbatim") || s.contains("preformatted") || s.contains("source")
    })
}

/// Whether a run in a monospace face is code.
fn monospace(font: Option<&str>) -> bool {
    font.is_some_and(|f| {
        let f = f.to_ascii_lowercase();
        ["mono", "courier", "consolas", "menlo", "typewriter"].iter().any(|m| f.contains(m))
    })
}

/// The edits for one paragraph, without the ones inside code, a tracked deletion or hidden text.
fn paragraph_fixes(para: &letra_doc::Paragraph, lang: &str, rules: &[&str]) -> Vec<Fix> {
    if verbatim(para.props.style.as_deref()) {
        return Vec::new();
    }
    let skip: Vec<std::ops::Range<usize>> =
        para.run_ranges().filter(|(_, c)| c.del.is_some() || c.hidden == Some(true) || monospace(c.font.as_deref())).map(|(r, _)| r).collect();
    let mut found = fixes(&para.text, lang, rules);
    found.retain(|f| !skip.iter().any(|r| f.start < r.end && f.end > r.start));
    found
}

/// How many edits each rule would make in the body: `{rule: count}` for the rules with any.
pub fn counts(doc: &letra_doc::Document, lang: &str) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for path in doc.para_paths(StoryRef::Body) {
        let Some(para) = doc.para(StoryRef::Body, &path) else { continue };
        for f in paragraph_fixes(para, lang, &RULES) {
            *out.entry(f.rule).or_insert(0) += 1;
        }
    }
    out
}

/// `academic.polish`.
pub(super) fn polish(s: &mut Session, v: &Value) -> CmdResult {
    let chosen: Vec<&str> = match v.get("rules").and_then(Value::as_array) {
        Some(list) => {
            let named: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
            if let Some(bad) = named.iter().find(|r| !RULES.contains(r)) {
                return Err(CmdError::Params(format!("unknown rule {bad:?}; use {RULES:?}")));
            }
            RULES.iter().copied().filter(|r| named.contains(r)).collect()
        }
        None => RULES.to_vec(),
    };
    let lang = p::str(v, "lang").map(str::to_string).or_else(|| super::super::default_lang(s)).unwrap_or_else(|| "en-US".into());
    let mut by_rule: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut paragraphs = 0usize;
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(para) = s.doc.para(StoryRef::Body, &path) else { continue };
        let found = paragraph_fixes(para, &lang, &chosen);
        if found.is_empty() {
            continue;
        }
        paragraphs += 1;
        let para = s.doc.para_mut(StoryRef::Body, &path)?;
        // Last to first, so the offsets still to come stay where they were.
        for f in found.iter().rev() {
            let props = para.props_of_char(f.start).clone();
            para.delete(f.start, f.end)?;
            para.insert_text(f.start, &f.to, &props)?;
            *by_rule.entry(f.rule).or_insert(0) += 1;
        }
        para.touch();
    }
    let total: usize = by_rule.values().sum();
    if total > 0 {
        s.clamp_selection();
        s.dirty = true;
    }
    Ok(json!({"fixed": total, "paragraphs": paragraphs, "rules": by_rule}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, lang: &str, rules: &[&str]) -> String {
        let mut t = text.to_string();
        for f in fixes(text, lang, rules).iter().rev() {
            t.replace_range(f.start..f.end, &f.to);
        }
        t
    }
    fn all(text: &str, lang: &str) -> String {
        apply(text, lang, &RULES)
    }

    #[test]
    fn spanish_quotes_are_angular_and_nest() {
        assert_eq!(all(r#"Dijo "hola" y "adiós"."#, "es-ES"), "Dijo «hola» y «adiós».");
        assert_eq!(all(r#"Dijo "él dijo "no" ayer" hoy"#, "es-ES"), "Dijo «él dijo “no” ayer» hoy");
    }

    #[test]
    fn english_and_german_quotes() {
        assert_eq!(all(r#"She said "stop"."#, "en-US"), "She said “stop”.");
        assert_eq!(all(r#"Er sagte "Halt"."#, "de-DE"), "Er sagte „Halt“.");
    }

    #[test]
    fn apostrophes_are_curly_and_inches_stay() {
        assert_eq!(all("don't and l'any, 'quoted' too", "en-US"), "don’t and l’any, 'quoted' too");
        assert_eq!(all(r#"a 5" screen"#, "en-US"), r#"a 5" screen"#);
    }

    #[test]
    fn three_dots_are_an_ellipsis_but_four_are_not() {
        assert_eq!(all("Wait... then", "en"), "Wait… then");
        assert_eq!(all("Wait.... then", "en"), "Wait.... then");
    }

    #[test]
    fn spaces_collapse_and_trail() {
        assert_eq!(all("one  two   three ", "en"), "one two three");
        assert_eq!(all("  indented  text", "en"), "  indented text");
    }

    #[test]
    fn space_before_punctuation_goes_but_not_in_french() {
        assert_eq!(all("Hola , mundo .", "es"), "Hola, mundo.");
        assert_eq!(all("Bonjour !", "fr"), "Bonjour !");
        assert_eq!(all("Hello !", "en"), "Hello!");
        assert_eq!(all("(see this )", "en"), "(see this)");
    }

    #[test]
    fn dashes_from_hyphens() {
        assert_eq!(all("word -- word", "en"), "word – word");
        assert_eq!(all("word - word", "en"), "word – word");
        assert_eq!(all("run --verbose now", "en"), "run --verbose now");
        assert_eq!(all("- item", "en"), "- item");
        assert_eq!(all("well-known", "en"), "well-known");
    }

    #[test]
    fn page_ranges_get_an_en_dash() {
        assert_eq!(all("see pp. 10-12 and p. 3", "en"), "see pp.\u{00A0}10–12 and p.\u{00A0}3");
        assert_eq!(all("date 10-12-2020", "en"), "date 10-12-2020");
        assert_eq!(all("ISBN 978-3-16", "en"), "ISBN 978-3-16");
    }

    #[test]
    fn units_and_labels_are_tied_with_a_no_break_space() {
        assert_eq!(all("5 kg of 20 %", "es"), "5\u{00A0}kg of 20\u{00A0}%");
        assert_eq!(all("see Figura 3 and Table 2", "es"), "see Figura\u{00A0}3 and Table\u{00A0}2");
        // `5 kgs` is not the unit kg; a plain number stays untouched.
        assert_eq!(all("5 kgs and 5 apples", "en"), "5 kgs and 5 apples");
    }

    #[test]
    fn a_rule_can_be_left_out() {
        assert_eq!(apply(r#"a "b" ..."#, "en", &["ellipsis"]), r#"a "b" …"#);
    }

    #[test]
    fn edits_never_overlap() {
        let f = fixes("pp. 10-12 -- \"x\"...", "en", &RULES);
        assert!(f.windows(2).all(|w| w[0].end <= w[1].start), "{f:?}");
    }
}
