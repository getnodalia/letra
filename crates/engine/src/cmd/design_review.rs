// SPDX-License-Identifier: MIT OR Apache-2.0
//! Review › Check Design: what makes a finished document look unfinished.
//!
//! A query command (`review.design`) that reads the body and answers `{"findings": [{"at",
//! "rule", "issue", "fix"}], "total", "words", "clean"}`. It is what the assistant runs on its
//! own work (and what a person can run on theirs): a document that is correct but reads as a
//! draft, such as a heading made by bolding Normal text, spacing made with empty paragraphs,
//! fonts that disagree, a table with no header row, or a long text with no page numbers. The
//! rules and their wording are our own. It never changes the document.

use letra_doc::{Block, Document, Paragraph, Path};
use serde_json::{Value, json};

use crate::{CmdResult, CommandSpec, Session};

/// Most findings reported: a hostile document cannot make the answer huge.
const MAX_FINDINGS: usize = 60;
/// Words above which a document is long enough to want headings and page numbers.
const LONG_WORDS: usize = 400;
/// A paragraph with more words than this is a wall of text.
const WALL_WORDS: usize = 170;
/// Empty paragraphs in a row that read as spacing made with Enter.
const BLANK_RUN: usize = 2;
/// A heading made by hand is at most this many characters.
const HEADING_CHARS: usize = 90;
/// Body text under this size (points) is hard to read.
const MIN_SIZE: f32 = 9.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("review.design", "Check Design", "Review › Proofing", check)
            .params(r#"{} → {findings: [{at: block index, rule, issue, fix}], total, words, clean}"#)
            .pure(),
    ]
}

fn check(s: &mut Session, _: &Value) -> CmdResult {
    let findings = findings(&s.doc);
    let total = findings.len();
    let shown: Vec<Value> = findings.into_iter().take(MAX_FINDINGS).collect();
    Ok(json!({"findings": shown, "total": total, "words": s.doc.word_count(), "clean": total == 0}))
}

struct Finding {
    at: Option<usize>,
    rule: &'static str,
    issue: String,
    fix: &'static str,
}

impl Finding {
    fn json(self) -> Value {
        json!({"at": self.at, "rule": self.rule, "issue": self.issue, "fix": self.fix})
    }
}

/// The design findings for `doc`, in document order.
pub fn findings(doc: &Document) -> Vec<Value> {
    let words = doc.word_count();
    let mut out: Vec<Finding> = Vec::new();
    let mut last_level: Option<u8> = None;
    let mut headings = 0usize;
    let mut has_title = false;
    let mut blank_start: Option<usize> = None;
    let mut blank_len = 0usize;
    let mut fonts: Vec<String> = Vec::new();
    let mut tiny = None;
    let mut empties = 0usize;

    let flush = |out: &mut Vec<Finding>, start: &mut Option<usize>, len: &mut usize| {
        if *len >= BLANK_RUN {
            out.push(Finding {
                at: *start,
                rule: "blankParagraphs",
                issue: format!("{len} empty paragraphs in a row are used as spacing"),
                fix: "Delete them and set Space Before or After on the paragraphs, or use a page break",
            });
        }
        *start = None;
        *len = 0;
    };

    for (i, block) in doc.body.iter().enumerate() {
        match &**block {
            Block::Para(p) => {
                let path = Path::top(i);
                let text = p.plain_text();
                let trimmed = text.trim();
                // `trim` also strips form feeds, so a manual page break would look empty.
                let breaks = text.contains('\u{c}') || p.props.page_break_before == Some(true);
                if trimmed.is_empty() && p.section.is_none() && p.objects.is_empty() && !breaks {
                    empties += 1;
                    if blank_start.is_none() {
                        blank_start = Some(i);
                    }
                    blank_len += 1;
                    continue;
                }
                flush(&mut out, &mut blank_start, &mut blank_len);
                let rp = doc.styles.resolve_para(&p.props);
                let style = p.props.style.as_deref().unwrap_or("Normal");
                if style == "Title" {
                    has_title = true;
                }
                if let Some(level) = rp.outline_level.filter(|l| *l < 9) {
                    headings += 1;
                    if let Some(prev) = last_level
                        && level > prev + 1
                    {
                        out.push(Finding {
                            at: Some(i),
                            rule: "headingOrder",
                            issue: format!("Heading {} follows Heading {}: a level is skipped", level + 1, prev + 1),
                            fix: "Use the next heading level so the outline has no gaps",
                        });
                    }
                    last_level = Some(level);
                } else if looks_like_heading(doc, p, trimmed, style) {
                    out.push(Finding {
                        at: Some(i),
                        rule: "fakeHeading",
                        issue: format!("\"{}\" looks like a heading but is {style} text made bold by hand", clip(trimmed, 40)),
                        fix: "Apply a Heading style (para.style) so it shows in the outline and the table of contents",
                    });
                } else if style == "Normal" && count_words(trimmed) > WALL_WORDS {
                    out.push(Finding {
                        at: Some(i),
                        rule: "wallOfText",
                        issue: format!("A paragraph of {} words with no break", count_words(trimmed)),
                        fix: "Split it, or turn the enumeration inside it into a list",
                    });
                }
                if has_space_alignment(trimmed) {
                    out.push(Finding {
                        at: Some(i),
                        rule: "spaceAlignment",
                        issue: "Text is lined up with runs of spaces".into(),
                        fix: "Use a table, a tab stop or paragraph indents instead",
                    });
                }
                scan_runs(doc, &path, p, &mut fonts, &mut tiny);
            }
            Block::Table(t) => {
                flush(&mut out, &mut blank_start, &mut blank_len);
                if t.rows.len() >= 2 && !t.props.look.header_row {
                    out.push(Finding {
                        at: Some(i),
                        rule: "tableHeader",
                        issue: "The table has no header row".into(),
                        fix: "Turn on Header Row (table.look {headerRow: true}) and repeat it with table.repeatHeader",
                    });
                }
                // Fonts and sizes inside the cells count like those of the body.
                let top = Path::top(i);
                for p in t.rows.iter().flat_map(|r| r.cells.iter()).flat_map(|c| c.blocks.iter()).filter_map(|b| b.as_para()) {
                    scan_runs(doc, &top, p, &mut fonts, &mut tiny);
                }
                // Shading or lines set by hand on the cells are a design too.
                let by_hand = t.rows.iter().flat_map(|r| r.cells.iter()).any(|c| c.props.shading.is_some() || c.props.borders.is_some());
                let plain = t.props.style.as_deref().is_none_or(|s| s == "TableNormal") && t.props.borders.is_none() && !by_hand;
                if plain && t.rows.len() >= 2 {
                    out.push(Finding {
                        at: Some(i),
                        rule: "tableStyle",
                        issue: "The table has no style: no borders, no shading".into(),
                        fix: "Apply a table style (table.style) or shade the header row",
                    });
                }
            }
        }
    }
    flush(&mut out, &mut blank_start, &mut blank_len);
    if empties >= 4 && !out.iter().any(|f| f.rule == "blankParagraphs") {
        out.push(Finding {
            at: None,
            rule: "blankParagraphs",
            issue: format!("{empties} empty paragraphs are scattered through the document"),
            fix: "Remove them and use paragraph spacing",
        });
    }
    if words >= 150 && !has_title && !out.iter().any(|f| f.rule == "noTitle") {
        let first_heading_is_h1 = headings > 0;
        if !first_heading_is_h1 {
            out.push(Finding { at: Some(0), rule: "noTitle", issue: "The document has no title".into(), fix: "Start with a Title paragraph" });
        }
    }
    if words >= LONG_WORDS && headings == 0 {
        out.push(Finding {
            at: None,
            rule: "noHeadings",
            issue: format!("{words} words with no headings"),
            fix: "Divide the text into sections with Heading 1 and Heading 2",
        });
    }
    if words >= LONG_WORDS && doc.last_section.footers.default.is_none() && doc.last_section.headers.default.is_none() {
        out.push(Finding {
            at: None,
            rule: "pageNumbers",
            issue: "A long document with no header, footer or page numbers".into(),
            fix: "Add page numbers (insert.pageNumber) and a footer",
        });
    }
    if fonts.len() >= 3 {
        out.push(Finding {
            at: None,
            rule: "fontMix",
            issue: format!("{} different fonts are set by hand: {}", fonts.len(), fonts.join(", ")),
            fix: "Set the fonts in the styles (styles.modify or design.themeFonts) and clear the direct formatting",
        });
    }
    if let Some((at, size)) = tiny {
        out.push(Finding {
            at: Some(at),
            rule: "tinyText",
            issue: format!("Text at {size} pt is hard to read"),
            fix: "Keep body text at 10 pt or more",
        });
    }
    out.into_iter().map(Finding::json).collect()
}

fn clip(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().nth(n).is_some() {
        out.push('…');
    }
    out
}

fn count_words(s: &str) -> usize {
    s.split_whitespace().count()
}

/// Whether the paragraph is short text that every character of is bold or large by hand, in a
/// plain style: a heading the person made with the Bold button.
fn looks_like_heading(doc: &Document, p: &Paragraph, text: &str, style: &str) -> bool {
    if style != "Normal" || text.chars().count() > HEADING_CHARS || text.ends_with(['.', ',', ';', ':']) || p.props.numbering.is_some() {
        return false;
    }
    let mut start = 0usize;
    let mut covered = 0usize;
    let mut emphasised = true;
    for run in &p.runs {
        let seg = p.text.get(start..start.saturating_add(run.len)).unwrap_or("");
        start = start.saturating_add(run.len);
        if seg.trim().is_empty() {
            continue;
        }
        covered += seg.len();
        let rc = doc.styles.resolve_char(p.props.style.as_deref(), &run.props);
        if !(rc.bold || rc.size >= 14.0) {
            emphasised = false;
            break;
        }
    }
    emphasised && covered > 0
}

/// Three spaces in a row inside the text, or two tabs in a row, are alignment made by hand.
fn has_space_alignment(text: &str) -> bool {
    text.contains("   ") || text.contains("\t\t")
}

/// Collects the fonts set directly on runs and the smallest direct size.
fn scan_runs(doc: &Document, path: &Path, p: &Paragraph, fonts: &mut Vec<String>, tiny: &mut Option<(usize, f32)>) {
    let at = path.0.first().map_or(0, |i| *i as usize);
    let mut start = 0usize;
    for run in &p.runs {
        let seg = p.text.get(start..start.saturating_add(run.len)).unwrap_or("");
        start = start.saturating_add(run.len);
        if seg.trim().is_empty() {
            continue;
        }
        if let Some(f) = &run.props.font
            && !fonts.iter().any(|x| x.eq_ignore_ascii_case(f))
        {
            fonts.push(f.clone());
        }
        let rc = doc.styles.resolve_char(p.props.style.as_deref(), &run.props);
        if rc.size < MIN_SIZE && !rc.hidden && (*tiny).is_none_or(|(_, s)| rc.size < s) && rc.vert_align == letra_doc::props::VertAlign::Baseline {
            *tiny = Some((at, rc.size));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(s: &mut Session, id: &str, p: Value) {
        s.run(id, &p).unwrap_or_else(|e| panic!("{id}: {e:?}"));
    }

    fn rules(s: &mut Session) -> Vec<String> {
        let r = s.run("review.design", &json!({})).unwrap();
        r["findings"].as_array().unwrap().iter().map(|f| f["rule"].as_str().unwrap().to_string()).collect()
    }

    fn para(s: &mut Session, style: &str, text: &str) {
        run(s, "para.style", json!({"style": style}));
        run(s, "text.insert", json!({"text": text, "raw": true}));
        run(s, "text.newParagraph", json!({}));
    }

    #[test]
    fn a_tidy_short_document_is_clean() {
        let mut s = Session::new(letra_doc::Document::new());
        para(&mut s, "Title", "Plan");
        para(&mut s, "Heading1", "Goals");
        para(&mut s, "Normal", "Ship it.");
        let r = s.run("review.design", &json!({})).unwrap();
        assert_eq!(r["clean"], json!(true), "{r}");
    }

    #[test]
    fn a_skipped_heading_level_and_a_fake_heading_are_found() {
        let mut s = Session::new(letra_doc::Document::new());
        para(&mut s, "Title", "Plan");
        para(&mut s, "Heading1", "Goals");
        para(&mut s, "Heading3", "Deep");
        run(&mut s, "para.style", json!({"style": "Normal"}));
        run(&mut s, "format.bold", json!({"value": true}));
        run(&mut s, "text.insert", json!({"text": "Next steps", "raw": true}));
        let r = rules(&mut s);
        assert!(r.contains(&"headingOrder".to_string()), "{r:?}");
        assert!(r.contains(&"fakeHeading".to_string()), "{r:?}");
    }

    #[test]
    fn empty_paragraphs_used_as_spacing_are_found() {
        let mut s = Session::new(letra_doc::Document::new());
        para(&mut s, "Title", "Plan");
        para(&mut s, "Normal", "One");
        run(&mut s, "text.newParagraph", json!({}));
        run(&mut s, "text.newParagraph", json!({}));
        run(&mut s, "text.insert", json!({"text": "Two", "raw": true}));
        assert!(rules(&mut s).contains(&"blankParagraphs".to_string()));
    }

    #[test]
    fn a_long_text_with_no_headings_or_page_numbers_is_found() {
        let mut s = Session::new(letra_doc::Document::new());
        para(&mut s, "Title", "Plan");
        let sentence = "The quick brown fox jumps over the lazy dog. ";
        let body: String = sentence.repeat(60);
        run(&mut s, "para.style", json!({"style": "Normal"}));
        run(&mut s, "text.insert", json!({"text": body, "raw": true}));
        let r = rules(&mut s);
        for want in ["noHeadings", "pageNumbers", "wallOfText"] {
            assert!(r.contains(&want.to_string()), "{want} in {r:?}");
        }
    }

    #[test]
    fn a_table_without_a_header_row_is_found_and_the_command_never_edits() {
        let mut s = Session::new(letra_doc::Document::new());
        para(&mut s, "Title", "Plan");
        run(&mut s, "insert.spreadsheet", json!({"values": [["a", "b"], ["1", "2"]], "header": false, "style": "GridTable1Light"}));
        run(&mut s, "table.look", json!({"headerRow": false}));
        let before = s.undo_depth();
        let r = rules(&mut s);
        assert!(r.contains(&"tableHeader".to_string()), "{r:?}");
        assert_eq!(s.undo_depth(), before);
    }

    #[test]
    fn tiny_text_inside_a_table_cell_is_found() {
        let mut s = Session::new(letra_doc::Document::new());
        para(&mut s, "Title", "Plan");
        run(&mut s, "insert.spreadsheet", json!({"values": [["a", "b"], ["1", "2"]], "style": "GridTable1Light"}));
        run(&mut s, "select.all", json!({}));
        run(&mut s, "format.size", json!({"size": 5}));
        assert!(rules(&mut s).contains(&"tinyText".to_string()));
    }

    #[test]
    fn a_hostile_document_gets_a_bounded_answer() {
        let mut s = Session::new(letra_doc::Document::new());
        for _ in 0..200 {
            run(&mut s, "text.newParagraph", json!({}));
            run(&mut s, "text.insert", json!({"text": "x   y", "raw": true}));
        }
        let r = s.run("review.design", &json!({})).unwrap();
        assert!(r["findings"].as_array().unwrap().len() <= MAX_FINDINGS);
    }
}
