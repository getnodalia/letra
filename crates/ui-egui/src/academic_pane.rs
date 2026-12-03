// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Academic pane: set the whole document in a style guide's look, polish its typography and
//! see what a supervisor, a reviewer or a LaTeX compile would catch (citations without a source,
//! cross-references to nothing, headings that skip a level, template text left in place…), each
//! finding a jump and, where there is one, a fix.

use egui::Ui;
use serde_json::{Value, json};

use crate::WordApp;
use crate::theme::{regular, semibold};

/// The format presets: engine id, name and what it sets, in the order they are offered.
fn presets() -> [(&'static str, String, String); 4] {
    [
        ("classic", tl!("Classic thesis").into(), tl!("Times 12, 1.5 spacing, justified, 3 cm binding margin").into()),
        ("apa7", tl!("APA 7").into(), tl!("Times 12, double spaced, indented paragraphs, 1 in margins").into()),
        ("ieee", tl!("IEEE paper").into(), tl!("Times 10, single spaced, narrow margins").into()),
        ("modern", tl!("Modern report").into(), tl!("Cambria text, Calibri headings in colour").into()),
    ]
}

/// What the writer chose in the pane, kept while it is open.
#[derive(Clone, Debug, PartialEq)]
struct Choice {
    preset: &'static str,
    numbered: bool,
}

impl Default for Choice {
    fn default() -> Self {
        Self { preset: "classic", numbered: true }
    }
}

/// References › Academic: format, polish and check.
pub fn academic(app: &mut WordApp, ui: &mut Ui) {
    let key = egui::Id::unique("academic_choice");
    let mut choice = ui.data(|d| d.get_temp::<Choice>(key)).unwrap_or_default();
    let findings = findings(app, ui);
    let mut run: Option<(&'static str, Value)> = None;
    let mut jump: Option<(Value, Option<Value>)> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.label(egui::RichText::new(tl!("Format the whole document the way a style guide asks, in one step.")).weak());
        ui.add_space(6.0);
        ui.label(egui::RichText::new(tl!("Style guide")).font(semibold(13.0)));
        for (id, name, about) in presets() {
            let picked = choice.preset == id;
            let r = ui.radio(picked, egui::RichText::new(name).font(regular(12.5)));
            ui.label(egui::RichText::new(about).small().weak());
            if r.clicked() {
                choice.preset = id;
            }
            ui.add_space(2.0);
        }
        ui.checkbox(&mut choice.numbered, tl!("Number the headings (1, 1.1, 1.1.1)"));
        ui.add_space(4.0);
        if ui.button(tl!("Format document")).clicked() {
            run = Some(("academic.format", json!({"preset": choice.preset, "numbering": choice.numbered})));
        }

        ui.add_space(10.0);
        ui.separator();
        ui.label(egui::RichText::new(tl!("Typography")).font(semibold(13.0)));
        let details = findings.iter().find(|f| f["rule"] == "typography").and_then(|f| f["args"]["n"].as_u64()).unwrap_or(0);
        let note = if details == 0 { tl!("Quotation marks, dashes and spaces are in order.").to_string() } else { polish_note(details) };
        ui.label(egui::RichText::new(note).small().weak());
        if ui.add_enabled(details > 0, egui::Button::new(tl!("Polish typography"))).clicked() {
            run = Some(("academic.polish", json!({})));
        }

        ui.add_space(10.0);
        ui.separator();
        ui.label(egui::RichText::new(tl!("Document check")).font(semibold(13.0)));
        let rest: Vec<&Value> = findings.iter().filter(|f| f["rule"] != "typography").collect();
        if rest.is_empty() {
            ui.label(egui::RichText::new(tl!("Nothing to fix: citations, references and headings are in order.")).weak());
        }
        for (kind, title) in [("error", tl!("Errors ({n})")), ("warning", tl!("Warnings ({n})")), ("tip", tl!("Tips ({n})"))] {
            let group: Vec<&&Value> = rest.iter().filter(|f| f["kind"] == kind).collect();
            if group.is_empty() {
                continue;
            }
            let heading = crate::i18n::fmt(title, &[("n", &group.len().to_string())]);
            egui::CollapsingHeader::new(egui::RichText::new(heading).font(semibold(13.0)))
                .id_salt(("academic", kind))
                .default_open(kind != "tip")
                .show(ui, |ui| {
                    for (k, f) in group.into_iter().enumerate() {
                        ui.push_id(k, |ui| {
                            let r = ui.add(egui::Button::new(egui::RichText::new(message(f)).font(regular(12.5))).frame(false).wrap());
                            if let Some(fix) = fix_text(f) {
                                ui.label(egui::RichText::new(fix).small().weak());
                            }
                            if r.clicked() {
                                jump = Some(((*f).clone(), None));
                            }
                            if let Some(a) = f.get("action").filter(|a| a.is_object())
                                && let Some(label) = a["label"].as_str()
                                && ui.small_button(tl!(label)).clicked()
                            {
                                jump = Some(((*f).clone(), Some(a.clone())));
                            }
                            ui.add_space(4.0);
                        });
                    }
                });
        }
    });

    ui.data_mut(|d| d.insert_temp(key, choice));
    if let Some((cmd, params)) = run {
        let _ = app.run(cmd, params);
    }
    if let Some((finding, action)) = jump {
        if let Some(pos) = finding.get("pos").filter(|p| p.is_object()) {
            let _ = app.run("caret.set", json!({"pos": pos}));
        }
        app.canvas.want_focus = true;
        if let Some(a) = action
            && let Some(cmd) = a["command"].as_str()
        {
            let _ = app.run(cmd, a.get("params").cloned().unwrap_or_else(|| json!({})));
        }
    }
}

/// "12 typographic details can be polished", in the interface language.
fn polish_note(n: u64) -> String {
    crate::i18n::tn(n, "{n} typographic detail can be polished", "{n} typographic details can be polished")
}

/// The findings for the document as it is now, kept until it changes.
fn findings(app: &mut WordApp, ui: &Ui) -> Vec<Value> {
    let key = egui::Id::unique("academic_findings");
    let stamp = (app.session.document_id(), app.session.rev());
    if let Some((s, v)) = ui.data(|d| d.get_temp::<((u64, u64), Vec<Value>)>(key))
        && s == stamp
    {
        return v;
    }
    let lang = letra_engine::cmd::academic::text_lang(&app.session);
    let v = letra_engine::cmd::academic::check(&app.session.doc, &lang);
    ui.data_mut(|d| d.insert_temp(key, (stamp, v.clone())));
    v
}

/// What a finding says, in the interface language. The engine's `issue` is English for scripts.
fn message(f: &Value) -> String {
    let arg = |k: &str| f["args"][k].as_str().map(str::to_string).or_else(|| f["args"][k].as_u64().map(|n| n.to_string())).unwrap_or_default();
    let with = |t: &str, pairs: &[(&str, &str)]| crate::i18n::fmt(t, pairs);
    match f["rule"].as_str().unwrap_or("") {
        "citationNoSource" => with(tl!("The citation \"{tag}\" has no source in the list"), &[("tag", &arg("tag"))]),
        "refBroken" => tl!("A cross-reference points at something that no longer exists").into(),
        "headingEmpty" => tl!("A heading has no text").into(),
        "headingOrder" => with(tl!("Heading {level} follows Heading {after}"), &[("level", &arg("level")), ("after", &arg("after"))]),
        "headingPeriod" => with(tl!("The heading \"{text}\" ends with a full stop"), &[("text", &arg("text"))]),
        "longParagraph" => with(tl!("A paragraph of {n} words"), &[("n", &arg("n"))]),
        "placeholder" => with(tl!("Template text is still here: \"{text}\""), &[("text", &arg("text"))]),
        "captionUnreferenced" => with(tl!("\"{text}\" is never mentioned in the text"), &[("text", &arg("text"))]),
        "sourceUnused" => with(tl!("The source \"{text}\" is never cited"), &[("text", &arg("text"))]),
        "noBibliography" => tl!("The text cites sources but has no bibliography").into(),
        "noToc" => with(tl!("{n} headings and no table of contents"), &[("n", &arg("n"))]),
        "docTitle" => tl!("The document has no title in its properties").into(),
        "docAuthor" => tl!("The document has no author in its properties").into(),
        _ => f["issue"].as_str().unwrap_or("").to_string(),
    }
}

/// How to put a finding right, in the interface language.
fn fix_text(f: &Value) -> Option<String> {
    Some(
        match f["rule"].as_str()? {
            "citationNoSource" => tl!("Add the source with References > Manage Sources"),
            "refBroken" => tl!("Delete it and insert the cross-reference again"),
            "headingEmpty" => tl!("Write the heading or give the paragraph the Normal style"),
            "headingOrder" => tl!("Use the next level down, so the outline has no gap"),
            "longParagraph" => tl!("Split it where the idea changes"),
            "placeholder" => tl!("Replace it with your own text"),
            "captionUnreferenced" => tl!("Refer to it with References > Cross-reference"),
            "sourceUnused" => tl!("A source that is not cited does not appear in the bibliography"),
            "noBibliography" => tl!("Insert it with References > Bibliography"),
            "noToc" => tl!("Put the caret where it goes and use References > Table of Contents"),
            "docTitle" | "docAuthor" => tl!("Set it in File > Info"),
            _ => return f["fix"].as_str().map(str::to_string),
        }
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    fn harness(app: WordApp) -> egui_kittest::Harness<'static, WordApp> {
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(320.0, 900.0)).build_ui_state(
            move |ui, app: &mut WordApp| {
                if fonts {
                    academic(app, ui);
                } else {
                    crate::theme::install_fonts_for(ui.ctx(), false);
                    fonts = true;
                }
            },
            app,
        );
        h.run_steps(4);
        h
    }

    fn app_with(text: &str) -> WordApp {
        WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text(text)), crate::Services::default())
    }

    #[test]
    fn format_button_sets_the_chosen_style_guide() {
        let mut h = harness(app_with("Hello"));
        h.get_by_role_and_label(Role::RadioButton, "APA 7").click();
        h.run_steps(2);
        h.get_by_label("Format document").click();
        h.run_steps(2);
        let app = h.state();
        assert_eq!(app.session.bib_style, "APA");
        assert!(!app.session.doc.numbering.nums.is_empty(), "the headings are numbered");
    }

    #[test]
    fn polish_is_offered_only_when_there_is_something_to_polish_and_fixes_it() {
        let mut h = harness(app_with("Dijo \"hola\"..."));
        h.get_by_label("Polish typography").click();
        h.run_steps(2);
        let text = h.state().session.doc.para(letra_doc::StoryRef::Body, &letra_doc::Path::top(0)).map(|p| p.plain_text());
        assert_eq!(text.as_deref(), Some("Dijo “hola”…"));
        assert!(h.query_by_label("Quotation marks, dashes and spaces are in order.").is_some());
    }

    #[test]
    fn findings_are_listed_in_plain_words_and_jump_to_the_text() {
        let mut h = harness(app_with("An opening\nLorem ipsum dolor sit amet"));
        h.get_by_label("Document check");
        let before = h.state().session.sel.focus.clone();
        h.get_by_label_contains("Template text is still here").click();
        h.run_steps(2);
        assert_ne!(h.state().session.sel.focus, before, "the caret went to the template text");
    }

    #[test]
    fn every_rule_the_engine_reports_has_a_message_and_a_fix() {
        for rule in [
            "citationNoSource",
            "refBroken",
            "headingEmpty",
            "headingOrder",
            "headingPeriod",
            "longParagraph",
            "placeholder",
            "captionUnreferenced",
            "sourceUnused",
            "noBibliography",
            "noToc",
            "docTitle",
            "docAuthor",
        ] {
            let f = json!({"rule": rule, "issue": "English", "args": {}});
            assert_ne!(message(&f), "English", "{rule} needs its own message");
            if rule != "headingPeriod" {
                assert!(fix_text(&f).is_some(), "{rule} needs its fix");
            }
        }
    }
}
