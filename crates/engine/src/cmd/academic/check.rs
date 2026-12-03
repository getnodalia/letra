// SPDX-License-Identifier: MIT OR Apache-2.0
//! `academic.check`: what a supervisor, a reviewer or a LaTeX compile would catch in a long text,
//! found before they do.
//!
//! Each finding is `{"kind": "error|warning|tip", "rule", "issue", "args"?, "where"?, "pos"?,
//! "fix"?, "action"?}` like the accessibility checker's: `where` is the paragraph path, `pos` a
//! place to put the caret there, `action` a command (`{"label", "command", "params"}`) that fixes
//! it, run with the caret at `pos`. `issue` is English for scripts and agents; the interface words
//! each rule itself from `rule` and `args`, so it can be translated.
//!
//! The rules are our own. They look at the body only: citations without a source, cross-references
//! to nothing, headings that skip a level or say nothing, figures and tables the text never
//! mentions, a bibliography that was never inserted, template text left in place, paragraphs that
//! run on for pages and the typographic details `academic.polish` fixes.

use super::polish;
use crate::cmd::citations::{caption_label, is_caption};
use letra_doc::para::InlineObject;
use letra_doc::{Document, Paragraph, Path, Pos, StoryRef};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Most findings reported (a hostile document can't make the report huge).
const MAX_FINDINGS: usize = 300;
/// Most of one kind of finding, so a document with a thousand of them still shows the others.
const MAX_PER_RULE: usize = 25;
/// A paragraph this long, in words, runs on.
const LONG_PARAGRAPH: usize = 350;
/// This many headings call for a table of contents.
const TOC_FROM: usize = 6;

/// Text the templates leave for the writer to replace, lowercase, in both languages.
const PLACEHOLDERS: &[&str] = &[
    "title of the thesis",
    "title of the paper",
    "title of the book",
    "your name",
    "name of your supervisor",
    "university name",
    "degree in …",
    "a subtitle that says",
    "author name",
    "authors' names",
    "replace this with your figure",
    "keyword one",
    "lorem ipsum",
    "título del trabajo",
    "título del artículo",
    "título del libro",
    "tu nombre",
    "nombre de tu tutor",
    "nombre de la universidad",
    "grado en …",
    "un subtítulo que diga",
    "nombre del autor",
    "nombres de las autoras",
    "sustituye esto por tu figura",
    "palabra clave uno",
];

fn at(path: &Path, off: usize) -> Pos {
    Pos { story: StoryRef::Body, path: path.clone(), off }
}

/// The name of a field, upper-cased, and its first argument.
fn field_of(instr: &str) -> (String, Option<&str>) {
    let mut words = instr.split_whitespace();
    (words.next().unwrap_or("").to_ascii_uppercase(), words.next())
}

/// The first word of the paragraph text that is template placeholder text, as it reads there.
fn placeholder(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    PLACEHOLDERS.iter().find_map(|p| lower.find(p).and_then(|i| text.get(i..i + p.len()).map(str::to_string)))
}

struct Findings {
    list: Vec<Value>,
}

impl Findings {
    fn count(&self, rule: &str) -> usize {
        self.list.iter().filter(|f| f["rule"] == rule).count()
    }
    fn push(&mut self, f: Value) {
        let rule = f["rule"].as_str().unwrap_or("").to_string();
        if self.list.len() < MAX_FINDINGS * 2 && self.count(&rule) < MAX_PER_RULE {
            self.list.push(f);
        }
    }
}

/// The findings for `doc`, errors first, then warnings, then tips (each in document order).
/// `lang` is the language of the text, for the typography rules.
pub fn check(doc: &Document, lang: &str) -> Vec<Value> {
    let mut out = Findings { list: Vec::new() };
    let paths = doc.para_paths(StoryRef::Body);
    let sources: HashSet<&str> = doc.sources.iter().map(|s| s.tag.as_str()).collect();
    let bookmarks: Vec<(String, Pos)> = doc.bookmarks();
    let bookmark_names: HashSet<&str> = bookmarks.iter().map(|(n, _)| n.as_str()).collect();

    let mut cited: HashSet<String> = HashSet::new();
    let mut referenced: HashSet<String> = HashSet::new();
    let mut captions: Vec<(Path, String)> = Vec::new();
    let (mut headings, mut has_toc, mut has_bibliography) = (0usize, false, false);
    let mut last_level: Option<u8> = None;
    let mut last_path: Option<Path> = None;
    let mut last_len = 0usize;

    for path in &paths {
        let Some(p) = doc.para(StoryRef::Body, path) else { continue };
        last_path = Some(path.clone());
        last_len = p.len();
        let style = p.props.style.as_deref().unwrap_or("");
        let in_toc = style.starts_with("TOC") || style.starts_with("Index");
        let text = p.plain_text();

        for (_, o) in p.objects_with_offsets() {
            let InlineObject::Field { instr, .. } = o else { continue };
            let (name, arg) = field_of(instr);
            match (name.as_str(), arg) {
                ("CITATION", Some(tag)) => {
                    cited.insert(tag.to_string());
                    if !sources.contains(tag) {
                        out.push(
                            json!({"kind": "error", "rule": "citationNoSource", "issue": format!("The citation \"{tag}\" has no source in the list"),
                            "args": {"tag": tag}, "where": path.0, "pos": at(path, 0), "fix": "Add the source with References > Manage Sources"}),
                        );
                    }
                }
                ("REF" | "PAGEREF" | "NOTEREF", Some(target)) if !in_toc => {
                    referenced.insert(target.to_string());
                    if !bookmark_names.contains(target) {
                        out.push(
                            json!({"kind": "error", "rule": "refBroken", "issue": "A cross-reference points at something that no longer exists",
                            "where": path.0, "pos": at(path, 0), "fix": "Delete it and insert the cross-reference again"}),
                        );
                    }
                }
                ("TOC", _) => has_toc = true,
                ("BIBLIOGRAPHY", _) => has_bibliography = true,
                _ => {}
            }
        }

        // Headings: a gap in the levels, no words, a full stop at the end.
        let level = doc.styles.resolve_para(&p.props).outline_level.filter(|l| *l < 9);
        if let Some(l) = level
            && !in_toc
        {
            if text.trim().is_empty() {
                out.push(json!({"kind": "warning", "rule": "headingEmpty", "issue": "A heading has no text", "where": path.0, "pos": at(path, 0),
                    "fix": "Write the heading or give the paragraph the Normal style"}));
            } else {
                headings += 1;
                if let Some(prev) = last_level
                    && l > prev + 1
                {
                    out.push(json!({"kind": "warning", "rule": "headingOrder", "issue": format!("Heading {} follows Heading {}", l + 1, prev + 1),
                        "args": {"level": l + 1, "after": prev + 1}, "where": path.0, "pos": at(path, 0), "fix": "Use the next level down, so the outline has no gap"}));
                }
                if text.trim_end().ends_with('.') {
                    out.push(json!({"kind": "tip", "rule": "headingPeriod", "issue": "A heading ends with a full stop", "where": path.0, "pos": at(path, 0),
                        "args": {"text": short(&text)}}));
                }
                last_level = Some(l);
            }
        } else if path.cell().is_none() && level.is_none() && !in_toc {
            let words = text.split_whitespace().count();
            if words > LONG_PARAGRAPH {
                out.push(json!({"kind": "tip", "rule": "longParagraph", "issue": format!("A paragraph of {words} words"), "args": {"n": words},
                    "where": path.0, "pos": at(path, 0), "fix": "Split it where the idea changes"}));
            }
        }

        if let Some(found) = placeholder(&text) {
            out.push(json!({"kind": "warning", "rule": "placeholder", "issue": format!("Template text is still here: \"{found}\""),
                "args": {"text": found}, "where": path.0, "pos": at(path, 0), "fix": "Replace it with your own text"}));
        }

        if is_caption(doc, p) && !style.ends_with("Block") {
            captions.push((path.clone(), short(&text)));
        }
    }

    // Captions the text never mentions: a figure nobody refers to is a figure nobody needs to see.
    let mentioned: HashSet<&Path> = bookmarks.iter().filter(|(n, _)| referenced.contains(n)).map(|(_, pos)| &pos.path).collect();
    for (path, text) in &captions {
        let named = doc.para(StoryRef::Body, path).is_some_and(|p: &Paragraph| caption_label(p, &p.plain_text()).is_some());
        if named && !mentioned.contains(path) {
            out.push(json!({"kind": "tip", "rule": "captionUnreferenced", "issue": format!("\"{text}\" is never mentioned in the text"),
                "args": {"text": text}, "where": path.0, "pos": at(path, 0), "fix": "Refer to it with References > Cross-reference"}));
        }
    }

    // The sources: cited and listed.
    if !cited.is_empty() {
        for src in doc.sources.iter().filter(|s| !cited.contains(&s.tag)) {
            let name = if src.title.is_empty() { src.tag.clone() } else { short(&src.title) };
            out.push(json!({"kind": "tip", "rule": "sourceUnused", "issue": format!("The source \"{name}\" is never cited"), "args": {"text": name},
                "fix": "A source that is not cited does not appear in the bibliography"}));
        }
        if !has_bibliography && let Some(end) = last_path {
            out.push(json!({"kind": "warning", "rule": "noBibliography", "issue": "The text cites sources but has no bibliography", "where": end.0,
                "pos": at(&end, last_len), "fix": "Insert it with References > Bibliography",
                "action": {"label": "Insert bibliography", "command": "references.bibliography", "params": {}}}));
        }
    }
    if headings >= TOC_FROM && !has_toc {
        out.push(json!({"kind": "tip", "rule": "noToc", "issue": format!("{headings} headings and no table of contents"), "args": {"n": headings},
            "fix": "Put the caret where it goes and use References > Table of Contents"}));
    }

    // Typography, as `academic.polish` would fix it.
    let counts = polish::counts(doc, lang);
    let total: usize = counts.values().sum();
    if total > 0 {
        out.push(json!({"kind": "tip", "rule": "typography", "issue": format!("{total} typographic details can be polished"), "args": {"n": total},
            "fix": "Quotation marks, ellipses, dashes, spaces and no-break spaces",
            "action": {"label": "Polish typography", "command": "academic.polish", "params": {}}}));
    }

    if doc.core.title.trim().is_empty() {
        out.push(json!({"kind": "tip", "rule": "docTitle", "issue": "The document has no title in its properties", "fix": "Set it in File > Info"}));
    }
    if doc.core.creator.trim().is_empty() || doc.core.creator == "Letra" {
        out.push(
            json!({"kind": "tip", "rule": "docAuthor", "issue": "The document has no author in its properties", "fix": "Set it in File > Info"}),
        );
    }

    let rank = |v: &Value| match v["kind"].as_str() {
        Some("error") => 0,
        Some("warning") => 1,
        _ => 2,
    };
    out.list.sort_by_key(rank);
    out.list.truncate(MAX_FINDINGS);
    out.list
}

/// The first words of `text`, for a message.
fn short(text: &str) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= 48 { t } else { format!("{}…", t.chars().take(47).collect::<String>()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_found_whatever_their_case() {
        assert_eq!(placeholder("Author: YOUR NAME here").as_deref(), Some("YOUR NAME"));
        assert_eq!(placeholder("Tutor: Nombre de tu tutor/a"), Some("Nombre de tu tutor".into()));
        assert_eq!(placeholder("Nothing to replace"), None);
    }

    #[test]
    fn short_keeps_the_start_of_long_text() {
        assert_eq!(short("a  b\nc"), "a b c");
        assert!(short(&"word ".repeat(40)).ends_with('…'));
    }
}
