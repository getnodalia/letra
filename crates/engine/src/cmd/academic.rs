// SPDX-License-Identifier: MIT OR Apache-2.0
//! Academic writing: a document set in a style guide's look in one step, its typography polished,
//! and a check of what a long, cited text most often gets wrong.
//!
//! This is the part of LaTeX people use a thesis class for (the page, the headings, the numbers,
//! the quotation marks, the cross-references that must not break) without writing LaTeX. Numbered
//! equations, theorems, citations and the long templates are in `references` and `sample_long`;
//! these commands act on a document that already exists, whoever made it.

mod check;
mod format;
mod polish;

use serde_json::Value;

use crate::{CmdResult, CommandSpec, Session};

pub use check::check;
pub use format::preset_ids;
pub use polish::{Fix, RULES as POLISH_RULES, counts as polish_counts, fixes as polish_fixes};

/// The language the typography and the checks follow: the document's, else the editing language.
pub fn text_lang(s: &Session) -> String {
    super::default_lang(s).unwrap_or_else(|| "en-US".into())
}

fn check_command(s: &mut Session, _: &Value) -> CmdResult {
    Ok(Value::Array(check(&s.doc, &text_lang(s))))
}

pub fn specs() -> Vec<CommandSpec> {
    const GROUP: &str = "References › Academic";
    vec![
        CommandSpec::new("academic.format", "Format Document", GROUP, format::format).params(
            r#"{"preset": "classic" (Times 12 at 1.5, justified, 3 cm binding margin) | "apa7" (Times 12 double spaced, indented paragraphs, 1 in) | "ieee" (Times 10 single spaced, narrow margins) | "modern" (Cambria body, Calibri headings), "fontSize"?: 6-24 pt, "lineSpacing"?: 0.8-3, "justify"?: bool, "paper"?: "a4" | "letter" | "keep" (default), "numbering"?: bool (number the headings 1, 1.1, 1.1.1, or stop numbering them; left out: unchanged), "citationStyle"?: bool (default true: set the citation style the guide asks for, APA for apa7 and IEEE for ieee)} → what was set; written into the styles and the page margins, so every paragraph follows"#,
        ),
        CommandSpec::new("academic.polish", "Polish Typography", GROUP, polish::polish).params(
            r#"{"rules"?: ["quotes" (the language's quotation marks), "ellipsis", "spaces" (double and trailing), "punctuation" (space before , . ; : ! ? )), "dashes" (-- and a spaced hyphen), "ranges" (pp. 10-12 with an en dash), "nbsp" (no-break space after a label and before a unit)], "lang"?: "es-ES" (default: the document's)} → {"fixed", "paragraphs", "rules": {rule: count}}; code, hidden text and tracked deletions are left alone"#,
        ),
        CommandSpec::new("academic.check", "Check Document", GROUP, check_command)
            .params(r#"{} → [{"kind": "error|warning|tip", "rule", "issue", "args"?, "where"?, "pos"?, "fix"?, "action"?: {"label", "command", "params"}}], errors first"#)
            .pure(),
    ]
}

#[cfg(test)]
mod tests;
