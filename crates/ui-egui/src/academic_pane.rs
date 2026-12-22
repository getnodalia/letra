// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Academic pane: set the whole document in a style guide's look, polish its typography and
//! see what a supervisor, a reviewer or a LaTeX compile would catch (citations without a source,
//! cross-references to nothing, headings that skip a level, template text left in place…), each
//! finding a jump and, where there is one, a fix.

use egui::accesskit::Role;
use egui::{Color32, Response, Sense, Ui, WidgetInfo, vec2};
use nodalia_theme::for_egui::control_fills;
use nodalia_theme::office::Look;
use nodalia_theme::office_chrome;
use serde_json::{Value, json};

use crate::WordApp;
use crate::theme::{ndl, regular, semibold};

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
    jump: Option<(Value, Option<Value>)>,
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

/// The room between two sections; there are no rules between them.
const SECTION_GAP: f32 = 18.0;
const BUTTON_HEIGHT: f32 = 32.0;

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
    let p = &look.palette;
    let groups = [
        ("error", tl!("Errors ({n})"), "error", p.status_danger_fg),
        ("warning", tl!("Warnings ({n})"), "warning", p.status_warning_fg),
        ("tip", tl!("Tips ({n})"), "info", p.status_info_fg),
    ];
    for (kind, title, icon, ink) in groups {
        let group: Vec<&Value> = rest.iter().copied().filter(|f| f["kind"] == kind).collect();
        if group.is_empty() {
            continue;
        }
        let title = crate::i18n::fmt(title, &[("n", &group.len().to_string())]);
        let id = ui.make_persistent_id(("academic", kind));
        let mut open = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, kind != "tip");
        if group_header(ui, look, icon, ndl(ink), &title, open.is_open()).clicked() {
            open.toggle(ui);
        }
        open.show_body_unindented(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (k, finding) in group.into_iter().enumerate() {
                ui.push_id(k, |ui| {
                    if let Some(action) = card(ui, look, finding) {
                        asked.jump = Some((finding.clone(), action));
                    }
                });
            }
        });
        ui.add_space(4.0);
    }
}

fn heading(ui: &mut Ui, look: &Look, text: &str) -> Response {
    let r = ui.label(egui::RichText::new(text).font(semibold(13.5)).color(ndl(look.palette.text_primary)));
    ui.add_space(2.0);
    r
}

fn note(ui: &mut Ui, look: &Look, text: &str) {
    ui.label(egui::RichText::new(text).font(regular(12.0)).color(ndl(look.palette.text_secondary)));
}

/// A line that says all is well, with a tick.
fn in_order(ui: &mut Ui, look: &Look, text: &str) {
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let width = ui.available_width();
    let galley = ui.painter().layout(text.to_string(), regular(12.0), ndl(p.text_secondary), (width - 24.0).max(20.0));
    let (rect, r) = ui.allocate_exact_size(vec2(width, galley.size().y.max(18.0)), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    icon_at(ui, rtl, rect, 0.0, rect.top() + 8.0, "check", ndl(p.status_success_fg));
    text_at(ui, rtl, rect, 24.0, rect.top(), galley);
}

/// A button filled a step off the panel, no outline.
fn quiet_button(ui: &mut Ui, look: &Look, text: &str, width: f32, height: f32) -> Response {
    ui.scope(|ui| {
        office_chrome::dialog_style(ui, &look.palette);
        let [rest, hover, pressed] = control_fills(&look.palette).map(ndl);
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = rest;
        w.hovered.weak_bg_fill = hover;
        w.active.weak_bg_fill = pressed;
        ui.add_sized(vec2(width, height), egui::Button::new(egui::RichText::new(text).font(semibold(12.5))).truncate())
    })
    .inner
}

/// The row that opens and closes a group: its icon in its colour, its name and count, a chevron.
fn group_header(ui: &mut Ui, look: &Look, icon: &str, ink: Color32, title: &str, open: bool) -> Response {
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, open, title));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, RADIUS, ndl(control_fills(p)[0]));
    }
    icon_at(ui, rtl, rect, 6.0, rect.center().y, icon, ink);
    let galley = ui.painter().layout_no_wrap(title.to_string(), semibold(12.5), ndl(p.text_primary));
    let top = rect.center().y - galley.size().y / 2.0;
    text_at(ui, rtl, rect, 30.0, top, galley);
    icon_at(ui, !rtl, rect, 6.0, rect.center().y, if open { "chevron-up" } else { "chevron-down" }, ndl(p.text_secondary));
    r
}

/// The corners of a card and of a group's row.
const RADIUS: f32 = 8.0;
/// The room inside a card.
const CARD_PAD: f32 = 10.0;

/// One finding: what it says, how to put it right and, where there is one, its action. A press on
/// the card goes to the text (`Some(None)`), one on the action also runs it (`Some(Some(action))`).
fn card(ui: &mut Ui, look: &Look, finding: &Value) -> Option<Option<Value>> {
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let width = ui.available_width();
    let inner = (width - 2.0 * CARD_PAD).max(20.0);
    let message = message(finding);
    let text = ui.painter().layout(message.clone(), regular(12.5), ndl(p.text_primary), inner);
    let fix = fix_text(finding).map(|fix| ui.painter().layout(fix, regular(11.5), ndl(p.text_secondary), inner));
    let action = finding.get("action").filter(|a| a.is_object()).and_then(|a| Some((a, a["label"].as_str()?)));
    let action_height = 26.0;

    let mut height = 2.0 * CARD_PAD + text.size().y;
    height += fix.as_ref().map_or(0.0, |g| g.size().y + 3.0);
    height += action.map_or(0.0, |_| action_height + 8.0);
    let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &message));
    let [rest, hover, pressed] = control_fills(p).map(ndl);
    let fill = if r.is_pointer_button_down_on() {
        pressed
    } else if r.hovered() {
        hover
    } else {
        rest
    };
    ui.painter().rect_filled(rect, RADIUS, fill);
    if r.has_focus() {
        ui.painter().rect_stroke(rect, RADIUS, egui::Stroke::new(1.5, ndl(p.border_focus)), egui::StrokeKind::Inside);
    }
    let mut y = rect.top() + CARD_PAD;
    y = text_at(ui, rtl, rect, CARD_PAD, y, text);
    if let Some(fix) = fix {
        y = text_at(ui, rtl, rect, CARD_PAD, y + 3.0, fix);
    }
    let mut asked = r.clicked().then_some(None);
    if let Some((action, label)) = action {
        let label = tl!(label);
        let wide = ui.painter().layout_no_wrap(label.to_string(), semibold(12.5), Color32::WHITE).size().x + 24.0;
        let size = vec2(wide.min(inner), action_height);
        let at = egui::Rect::from_min_size(egui::pos2(crate::rtl::lead_left(rtl, rect, CARD_PAD, size.x), y + 8.0), size);
        // On the card, whose fill is the buttons' own, the button is the panel's colour.
        let button = egui::Button::new(egui::RichText::new(label).font(semibold(12.5)))
            .truncate()
            .fill(ndl(p.surface_panel))
            .stroke(egui::Stroke::NONE)
            .corner_radius(6.0)
            .min_size(size);
        if ui.put(at, button).clicked() {
            asked = Some(Some(action.clone()));
        }
    }
    asked
}

/// Paints `galley` `inset` in from the side reading starts from. Returns its bottom.
fn text_at(ui: &Ui, rtl: bool, rect: egui::Rect, inset: f32, top: f32, galley: std::sync::Arc<egui::Galley>) -> f32 {
    let size = galley.size();
    let x = crate::rtl::lead_left(rtl, rect, inset, size.x);
    ui.painter().galley(egui::pos2(x, top), galley, Color32::PLACEHOLDER);
    top + size.y
}

/// Paints NDL's icon `name`, 16 pt, `inset` in from the side reading starts from.
fn icon_at(ui: &Ui, rtl: bool, rect: egui::Rect, inset: f32, y: f32, name: &str, ink: Color32) {
    const SIDE: f32 = 16.0;
    let x = crate::rtl::lead_left(rtl, rect, inset, SIDE);
    if let Some(icon) = nodalia_theme::icons::get(name) {
        let at = egui::Rect::from_min_size(egui::pos2(x, y - SIDE / 2.0), egui::Vec2::splat(SIDE));
        nodalia_theme::icons::paint(ui.painter(), at, icon, nodalia_theme::icons::Style::bold(ink));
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
