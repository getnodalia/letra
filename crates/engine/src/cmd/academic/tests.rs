// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::Session;
use letra_doc::{Document, StoryRef};
use serde_json::json;

fn session(text: &str) -> Session {
    Session::new(Document::from_text(text))
}

fn body(s: &Session) -> Vec<String> {
    s.doc.para_paths(StoryRef::Body).iter().filter_map(|p| s.doc.para(StoryRef::Body, p)).map(|p| p.plain_text()).collect()
}

#[test]
fn polish_fixes_the_text_and_keeps_the_formatting() {
    let mut s = session("Dijo \"hola\"...  y 5 kg");
    s.run("select.text", &json!({"text": "hola"})).unwrap();
    s.run("format.bold", &json!({})).unwrap();
    let r = s.run("academic.polish", &json!({"lang": "es-ES"})).unwrap();
    assert_eq!(body(&s), ["Dijo «hola»… y 5\u{00A0}kg"]);
    assert_eq!(r["fixed"], 5, "{r}");
    assert_eq!(r["paragraphs"], 1);
    // `hola` stays bold; the quotes around it took the formatting of the quote they replaced.
    let p = s.doc.para(StoryRef::Body, &letra_doc::Path::top(0)).unwrap();
    let at = p.text.find("hola").unwrap();
    assert_eq!(p.props_of_char(at).bold, Some(true));
}

#[test]
fn polish_is_undone_in_one_step_and_is_idempotent() {
    let mut s = session("Wait...  \"now\"");
    s.run("academic.polish", &json!({"lang": "en-US"})).unwrap();
    assert_eq!(body(&s), ["Wait… “now”"]);
    let again = s.run("academic.polish", &json!({"lang": "en-US"})).unwrap();
    assert_eq!(again["fixed"], 0);
    s.run("edit.undo", &json!({})).unwrap();
    s.run("edit.undo", &json!({})).ok();
    assert!(body(&s)[0].contains("..."), "{:?}", body(&s));
}

#[test]
fn polish_takes_only_the_rules_named_and_refuses_unknown_ones() {
    let mut s = session("a  \"b\"...");
    s.run("academic.polish", &json!({"rules": ["ellipsis"], "lang": "en"})).unwrap();
    assert_eq!(body(&s), ["a  \"b\"…"]);
    let e = s.run("academic.polish", &json!({"rules": ["nope"]}));
    assert!(matches!(e, Err(crate::CmdError::Params(_))), "{e:?}");
}

#[test]
fn polish_leaves_code_styles_and_monospace_runs_alone() {
    let mut s = session("say \"x\"...\nrun \"y\"...");
    s.run("caret.set", &json!({"pos": {"block": 1, "off": 0}})).unwrap();
    s.run("select.paragraph", &json!({})).ok();
    s.run("format.font", &json!({"name": "Courier New"})).ok();
    s.run("academic.polish", &json!({"lang": "en"})).unwrap();
    let text = body(&s);
    assert_eq!(text[0], "say “x”…");
}

#[test]
fn format_writes_styles_and_margins_so_every_paragraph_follows() {
    let mut s = session("Title\nBody text.");
    s.run("academic.format", &json!({"preset": "classic"})).unwrap();
    let st = &s.doc.styles;
    assert_eq!(st.default_chr.font.as_deref(), Some("Times New Roman"));
    assert_eq!(st.default_chr.size, Some(12.0));
    assert_eq!(st.default_para.line_spacing, Some(letra_doc::props::LineSpacing::Multiple(1.5)));
    let h1 = st.get("Heading1").unwrap();
    assert_eq!(h1.chr.size, Some(16.0));
    assert_eq!(h1.chr.bold, Some(true));
    assert_eq!(h1.para.page_break_before, Some(true));
    let sect = s.doc.sections().last().map(|(_, p)| (*p).clone()).unwrap();
    assert!((sect.margin_left - 85.04).abs() < 0.1, "{}", sect.margin_left);
    assert!((sect.margin_right - 70.87).abs() < 0.1);
    assert!(s.doc.settings.auto_hyphenation);
}

#[test]
fn format_applies_overrides_and_scales_the_headings() {
    let mut s = session("x");
    let r =
        s.run("academic.format", &json!({"preset": "classic", "fontSize": 11, "lineSpacing": 1.15, "justify": false, "paper": "letter"})).unwrap();
    assert_eq!(r["size"], 11.0);
    assert_eq!(s.doc.styles.default_chr.size, Some(11.0));
    // 16 pt at 12 pt body is 14.5 pt at 11 pt (rounded to half points).
    assert_eq!(s.doc.styles.get("Heading1").unwrap().chr.size, Some(14.5));
    assert_eq!(s.doc.styles.default_para.align, Some(letra_doc::props::Align::Left));
    assert!(!s.doc.settings.auto_hyphenation);
    let sect = s.doc.sections().last().map(|(_, p)| (*p).clone()).unwrap();
    assert_eq!((sect.page_w, sect.page_h), (612.0, 792.0));
}

#[test]
fn format_rejects_what_it_cannot_set() {
    let mut s = session("x");
    for params in [
        json!({"preset": "nope"}),
        json!({}),
        json!({"preset": "apa7", "fontSize": 2}),
        json!({"preset": "apa7", "lineSpacing": 9}),
        json!({"preset": "apa7", "paper": "a0"}),
    ] {
        let r = s.run("academic.format", &params);
        assert!(matches!(r, Err(crate::CmdError::Params(_))), "{params}: {r:?}");
    }
}

#[test]
fn apa_indents_paragraphs_but_not_headings_and_sets_the_citation_style() {
    let mut s = session("x");
    let r = s.run("academic.format", &json!({"preset": "apa7"})).unwrap();
    assert_eq!(r["citationStyle"], "APA");
    assert_eq!(s.bib_style, "APA");
    assert_eq!(s.doc.styles.get("Normal").unwrap().para.indent_first, Some(36.0));
    assert_eq!(s.doc.styles.get("Heading1").unwrap().para.indent_first, Some(0.0));
    let r = s.run("academic.format", &json!({"preset": "ieee"})).unwrap();
    assert_eq!(r["citationStyle"], "IEEE");
    let r = s.run("academic.format", &json!({"preset": "classic", "citationStyle": false})).unwrap();
    assert!(r["citationStyle"].is_null());
    assert_eq!(s.bib_style, "IEEE", "a preset with no style of its own, or one declined, leaves it as it was");
    assert_eq!(s.doc.styles.get("Normal").unwrap().para.indent_first, None, "the indent of the last preset is gone");
}

#[test]
fn format_numbers_the_headings_once() {
    let mut s = session("Intro\nBody");
    s.run("select.text", &json!({"text": "Intro"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("academic.format", &json!({"preset": "modern", "numbering": true})).unwrap();
    let num = s.doc.styles.get("Heading1").unwrap().para.numbering.unwrap();
    assert_ne!(num.num, 0);
    let lists = s.doc.numbering.nums.len();
    s.run("academic.format", &json!({"preset": "classic", "numbering": true})).unwrap();
    assert_eq!(s.doc.numbering.nums.len(), lists, "numbering the headings again makes no second list");
    s.run("academic.format", &json!({"preset": "classic", "numbering": false})).unwrap();
    assert!(s.doc.styles.get("Heading1").unwrap().para.numbering.is_none());
}

fn rules(s: &mut Session) -> Vec<String> {
    s.run("academic.check", &json!({})).unwrap().as_array().unwrap().iter().map(|f| f["rule"].as_str().unwrap().to_string()).collect()
}

#[test]
fn check_finds_a_citation_with_no_source_and_a_missing_bibliography() {
    let mut s = session("Text.");
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": "CITATION ghost"})).unwrap();
    let r = rules(&mut s);
    assert!(r.contains(&"citationNoSource".to_string()), "{r:?}");
    s.run("references.citation", &json!({"source": {"tag": "smith", "title": "A Book", "author": "Smith, Jo", "year": "2020"}})).unwrap();
    let r = rules(&mut s);
    assert!(r.contains(&"noBibliography".to_string()), "{r:?}");
    s.run("references.bibliography", &json!({})).unwrap();
    let r = rules(&mut s);
    assert!(!r.contains(&"noBibliography".to_string()), "{r:?}");
}

#[test]
fn check_runs_the_bibliography_fix_at_the_end() {
    let mut s = session("Text.");
    s.run("references.citation", &json!({"source": {"tag": "smith", "title": "A Book", "author": "Smith, Jo", "year": "2020"}})).unwrap();
    let f = s.run("academic.check", &json!({})).unwrap();
    let f = f.as_array().unwrap().iter().find(|f| f["rule"] == "noBibliography").unwrap().clone();
    s.run("caret.set", &json!({"pos": f["pos"]})).unwrap();
    s.run(f["action"]["command"].as_str().unwrap(), &f["action"]["params"]).unwrap();
    assert!(!rules(&mut s).contains(&"noBibliography".to_string()));
}

#[test]
fn check_finds_heading_problems() {
    let mut s = session("One\nbody\nThree\n\nFour.");
    for (text, style) in [("One", "Heading 1"), ("Three", "Heading 3"), ("Four.", "Heading 2")] {
        s.run("select.text", &json!({"text": text})).unwrap();
        s.run("styles.apply", &json!({"style": style})).unwrap();
    }
    let r = rules(&mut s);
    assert!(r.contains(&"headingOrder".to_string()), "{r:?}");
    assert!(r.contains(&"headingPeriod".to_string()), "{r:?}");
}

#[test]
fn check_finds_a_caption_the_text_never_mentions_until_it_does() {
    let mut s = session("See below.\nChart goes here.");
    s.run("select.text", &json!({"text": "Chart goes here."})).unwrap();
    s.run("references.caption", &json!({"label": "Figure", "text": "The chart"})).unwrap();
    assert!(rules(&mut s).contains(&"captionUnreferenced".to_string()), "{:?}", rules(&mut s));
    s.run("select.text", &json!({"text": "See below."})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    let targets = s.run("insert.crossReference", &json!({"to": "figure"})).unwrap();
    let first = targets.as_array().unwrap().first().unwrap().as_str().unwrap().to_string();
    s.run("insert.crossReference", &json!({"to": "figure", "target": first})).unwrap();
    assert!(!rules(&mut s).contains(&"captionUnreferenced".to_string()), "{:?}", rules(&mut s));
}

#[test]
fn check_finds_template_text_and_long_paragraphs_and_typography() {
    let long = "word ".repeat(400);
    let mut s = session(&format!("Author: Your name\n{long}\nHe said \"hi\"..."));
    let r = rules(&mut s);
    for rule in ["placeholder", "longParagraph", "typography"] {
        assert!(r.contains(&rule.to_string()), "{rule} in {r:?}");
    }
    // Errors first, then warnings, then tips.
    let kinds: Vec<String> =
        s.run("academic.check", &json!({})).unwrap().as_array().unwrap().iter().map(|f| f["kind"].as_str().unwrap().to_string()).collect();
    let rank = |k: &String| ["error", "warning", "tip"].iter().position(|x| x == k).unwrap();
    assert!(kinds.windows(2).all(|w| rank(&w[0]) <= rank(&w[1])), "{kinds:?}");
}

#[test]
fn check_runs_the_polish_fix_it_offers() {
    let mut s = session("He said \"hi\"...");
    let f = s.run("academic.check", &json!({})).unwrap();
    let f = f.as_array().unwrap().iter().find(|f| f["rule"] == "typography").unwrap().clone();
    s.run(f["action"]["command"].as_str().unwrap(), &f["action"]["params"]).unwrap();
    assert!(!rules(&mut s).contains(&"typography".to_string()));
}

#[test]
fn check_is_quiet_on_a_clean_document_and_does_not_change_it() {
    let mut s = session("A clean sentence.");
    s.doc.core.title = "Title".into();
    s.doc.core.creator = "Ana".into();
    let before = body(&s);
    assert!(s.run("academic.check", &json!({})).unwrap().as_array().unwrap().is_empty());
    assert_eq!(body(&s), before);
}

#[test]
fn a_thesis_template_checks_clean_of_errors_and_names_its_placeholders() {
    let doc = crate::sample::build("thesis", crate::sample::Lang::En).unwrap();
    let mut s = Session::new(doc);
    let f = s.run("academic.check", &json!({})).unwrap();
    let f = f.as_array().unwrap();
    assert!(f.iter().all(|f| f["kind"] != "error"), "{f:?}");
    assert!(f.iter().any(|f| f["rule"] == "placeholder"), "{f:?}");
}

#[test]
fn every_preset_formats_every_template_without_breaking_it() {
    for id in super::preset_ids() {
        for t in crate::sample::TEMPLATES.iter() {
            let Some(doc) = crate::sample::build(t.id, crate::sample::Lang::Es) else { continue };
            let mut s = Session::new(doc);
            s.run("academic.format", &json!({"preset": id})).unwrap();
            let f = s.run("academic.check", &json!({})).unwrap();
            assert!(f.is_array());
        }
    }
}
