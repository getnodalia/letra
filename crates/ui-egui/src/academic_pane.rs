// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Academic pane: set the whole document in a style guide's look, polish its typography and
//! see what a supervisor, a reviewer or a LaTeX compile would catch (citations without a source,
//! cross-references to nothing, headings that skip a level, template text left in place…), each
//! finding a jump and, where there is one, a fix.

use egui::{Ui, vec2};
use nodalia_theme::office::Look;
use nodalia_theme::office_chrome;
use serde_json::{Value, json};

use crate::WordApp;
use crate::pane_parts::{BUTTON_HEIGHT, Finding, SECTION_GAP, groups, heading, in_order, note, quiet_button};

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

/// What the writer asked for this frame.
#[derive(Default)]
struct Asked {
    /// A command and its params.
    run: Option<(&'static str, Value)>,
    /// A finding to go to, and its action when that was pressed.
    jump: Option<Finding>,
}

/// References › Academic: format, polish and check.
pub fn academic(app: &mut WordApp, ui: &mut Ui) {
    let key = egui::Id::unique("academic_choice");
    let mut choice = ui.data(|d| d.get_temp::<Choice>(key)).unwrap_or_default();
    let findings = findings(app, ui);
    let look = crate::backstage::look(ui);
    let mut asked = Asked::default();

    egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
        format_section(ui, &look, &mut choice, &mut asked);
        ui.add_space(SECTION_GAP);
        typography_section(ui, &look, &findings, &mut asked);
        ui.add_space(SECTION_GAP);
        check_section(ui, &look, &findings, &mut asked);
        ui.add_space(8.0);
    });

    ui.data_mut(|d| d.insert_temp(key, choice));
    if let Some((cmd, params)) = asked.run {
        let _ = app.run(cmd, params);
    }
    if let Some((finding, action)) = asked.jump {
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

/// The style guide, what it sets, and the button that applies it.
fn format_section(ui: &mut Ui, look: &Look, choice: &mut Choice, asked: &mut Asked) {
    let title = heading(ui, look, tl!("Style guide"));
    let presets = presets();
    let current = presets.iter().find(|(id, ..)| *id == choice.preset).or(presets.first());
    let row = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = 30.0;
    let combo = nodalia_ui::ComboBox::from_id_salt("academic_guide")
        .width(ui.available_width())
        .selected_text(current.map_or("", |(_, name, _)| name.as_str()))
        .show_ui(ui, |ui| {
            for (id, name, _) in &presets {
                ui.selectable_value(&mut choice.preset, *id, name.as_str());
            }
        });
    ui.spacing_mut().interact_size.y = row;
    combo.response.labelled_by(title.id);
    if let Some((_, _, about)) = current {
        note(ui, look, about);
    }
    ui.add_space(4.0);
    ui.checkbox(&mut choice.numbered, tl!("Number the headings (1, 1.1, 1.1.1)"));
    ui.add_space(6.0);
    let format = office_chrome::primary_button(&look.palette, tl!("Format document")).wrap_mode(egui::TextWrapMode::Truncate);
    let format = ui
        .add_sized(vec2(ui.available_width(), BUTTON_HEIGHT), format)
        .on_hover_text(tl!("Format the whole document the way a style guide asks, in one step."));
    if format.clicked() {
        asked.run = Some(("academic.format", json!({"preset": choice.preset, "numbering": choice.numbered})));
    }
}

/// What the typographic polish would change, and the button that does it.
fn typography_section(ui: &mut Ui, look: &Look, findings: &[Value], asked: &mut Asked) {
    heading(ui, look, tl!("Typography"));
    let details = findings.iter().find(|f| f["rule"] == "typography").and_then(|f| f["args"]["n"].as_u64()).unwrap_or(0);
    if details == 0 {
        in_order(ui, look, tl!("Quotation marks, dashes and spaces are in order."));
        return;
    }
    note(ui, look, &polish_note(details));
    ui.add_space(4.0);
    let polish = quiet_button(ui, look, tl!("Polish typography"), ui.available_width(), BUTTON_HEIGHT);
    if polish.clicked() {
        asked.run = Some(("academic.polish", json!({})));
    }
}

/// The findings, a card each, grouped by how much they matter.
fn check_section(ui: &mut Ui, look: &Look, findings: &[Value], asked: &mut Asked) {
    heading(ui, look, tl!("Document check"));
    let rest: Vec<&Value> = findings.iter().filter(|f| f["rule"] != "typography").collect();
    if rest.is_empty() {
        in_order(ui, look, tl!("Nothing to fix: citations, references and headings are in order."));
        return;
    }
    if let Some(jump) = groups(ui, look, "academic", &rest, |f| (message(f), fix_text(f))) {
        asked.jump = Some(jump);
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
        assert!(h.query_by_role(Role::RadioButton).is_none(), "the guide is a dropdown");
        h.get_by_role(Role::ComboBox).click();
        h.run_steps(4);
        h.get_by_label("APA 7").click();
        h.run_steps(4);
        assert!(h.query_by_label("Times 12, double spaced, indented paragraphs, 1 in margins").is_some(), "says what the guide sets");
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
        assert!(h.query_by_label("Polish typography").is_none(), "nothing left to polish, no dead button");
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
    fn a_group_of_findings_opens_and_closes_with_its_row() {
        let mut h = harness(app_with("An opening\nLorem ipsum dolor sit amet"));
        h.get_by_label("Warnings (1)").click();
        h.run_steps(20);
        assert!(h.query_by_label_contains("Template text is still here").is_none(), "closed");
        h.get_by_label("Tips (2)").click();
        h.run_steps(20);
        assert!(h.query_by_label("The document has no title in its properties").is_some(), "open");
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
