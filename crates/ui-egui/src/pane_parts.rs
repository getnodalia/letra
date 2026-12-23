// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the task panes are drawn with, after Nodalia Design: section titles, notes, quiet buttons,
//! filled cards and groups of findings. No outlines and no rules between sections.

use egui::accesskit::Role;
use egui::{Color32, Response, Sense, Ui, WidgetInfo, vec2};
use nodalia_theme::for_egui::control_fills;
use nodalia_theme::office::Look;
use nodalia_theme::office_chrome;
use nodalia_theme::office_prefs::selected_fill;
use serde_json::Value;

use crate::theme::{ndl, regular, semibold};

/// The room between two sections.
pub(crate) const SECTION_GAP: f32 = 18.0;
/// The height of a pane's main buttons.
pub(crate) const BUTTON_HEIGHT: f32 = 32.0;
/// The corners of a card and of a group's row.
const RADIUS: f32 = 8.0;
/// The room inside a card.
const CARD_PAD: f32 = 10.0;

/// A finding that was pressed, and its action when that was.
pub(crate) type Finding = (Value, Option<Value>);

/// A checker's findings, a card each, in groups by how much they matter (`kind`: `error`,
/// `warning`, `tip`; tips start closed). `words` says what a finding is and how to put it right.
/// Returns the one pressed this frame.
pub(crate) fn groups(
    ui: &mut Ui,
    look: &Look,
    salt: &str,
    findings: &[&Value],
    words: impl Fn(&Value) -> (String, Option<String>),
) -> Option<Finding> {
    let p = &look.palette;
    let kinds = [
        ("error", tl!("Errors ({n})"), "error", p.status_danger_fg),
        ("warning", tl!("Warnings ({n})"), "warning", p.status_warning_fg),
        ("tip", tl!("Tips ({n})"), "info", p.status_info_fg),
    ];
    let mut pressed = None;
    for (kind, title, icon, ink) in kinds {
        let group: Vec<&Value> = findings.iter().copied().filter(|f| f["kind"] == kind).collect();
        if group.is_empty() {
            continue;
        }
        let title = crate::i18n::fmt(title, &[("n", &group.len().to_string())]);
        let id = ui.make_persistent_id((salt, kind));
        let mut open = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, kind != "tip");
        if group_header(ui, look, icon, ndl(ink), &title, open.is_open()).clicked() {
            open.toggle(ui);
        }
        open.show_body_unindented(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (k, finding) in group.into_iter().enumerate() {
                ui.push_id(k, |ui| {
                    if let Some(action) = card(ui, look, finding, words(finding)) {
                        pressed = Some((finding.clone(), action));
                    }
                });
            }
        });
        ui.add_space(4.0);
    }
    pressed
}

/// A card that holds other widgets: filled a step off the panel, with fields that are part of it
/// and buttons in the panel's colour. Its width is the pane's.
pub(crate) fn filled_card<R>(ui: &mut Ui, look: &Look, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = &look.palette;
    let card = egui::Frame::NONE.fill(ndl(control_fills(p)[0])).corner_radius(RADIUS).inner_margin(CARD_PAD);
    card.show(ui, |ui| {
        ui.set_width(ui.available_width());
        office_chrome::dialog_style(ui, p);
        let [_, hover, pressed] = control_fills(p).map(ndl);
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = ndl(p.surface_panel);
        w.hovered.weak_bg_fill = hover;
        w.active.weak_bg_fill = pressed;
        add(ui)
    })
    .inner
}

pub(crate) fn heading(ui: &mut Ui, look: &Look, text: &str) -> Response {
    let r = ui.label(egui::RichText::new(text).font(semibold(13.5)).color(ndl(look.palette.text_primary)));
    ui.add_space(2.0);
    r
}

pub(crate) fn note(ui: &mut Ui, look: &Look, text: &str) {
    ui.label(egui::RichText::new(text).font(regular(12.0)).color(ndl(look.palette.text_secondary)));
}

/// A line that says all is well, with a tick.
pub(crate) fn in_order(ui: &mut Ui, look: &Look, text: &str) {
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
pub(crate) fn quiet_button(ui: &mut Ui, look: &Look, text: &str, width: f32, height: f32) -> Response {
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

/// Makes the plain buttons, drop-downs and fields drawn in `ui` from here on the pane's own: filled
/// a step off the panel, no outline.
pub(crate) fn pane_style(ui: &mut Ui, look: &Look) {
    office_chrome::dialog_style(ui, &look.palette);
    let [rest, hover, pressed] = control_fills(&look.palette).map(ndl);
    let v = ui.visuals_mut();
    v.widgets.inactive.weak_bg_fill = rest;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.active.weak_bg_fill = pressed;
    v.widgets.open.weak_bg_fill = pressed;
    v.text_edit_bg_color = Some(rest);
}

/// The button of what a pane is for, in the accent, across the pane.
pub(crate) fn main_button(ui: &mut Ui, look: &Look, text: &str, enabled: bool) -> Response {
    let size = vec2(ui.available_width(), BUTTON_HEIGHT);
    ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, office_chrome::primary_button(&look.palette, text).wrap_mode(egui::TextWrapMode::Truncate)))
        .inner
}

/// A drop-down across the pane, named by `label`, with `items` in it. Returns the one picked.
pub(crate) fn dropdown(ui: &mut Ui, salt: &str, label: egui::Id, items: &[&str], current: usize) -> Option<usize> {
    let mut pick = current;
    let row = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = 30.0;
    let combo = nodalia_ui::ComboBox::from_id_salt(salt)
        .width(ui.available_width())
        .selected_text(items.get(current).copied().unwrap_or(""))
        .show_ui(ui, |ui| {
            for (i, item) in items.iter().enumerate() {
                ui.selectable_value(&mut pick, i, *item);
            }
        });
    ui.spacing_mut().interact_size.y = row;
    combo.response.labelled_by(label);
    (pick != current).then_some(pick)
}

/// A field across the pane, under its label.
pub(crate) fn field(ui: &mut Ui, look: &Look, label: &str, edit: egui::TextEdit<'_>) -> Response {
    let label = ui.label(egui::RichText::new(label).font(regular(12.0)).color(ndl(look.palette.text_secondary)));
    ui.add(edit.desired_width(ui.available_width()).margin(egui::Margin::symmetric(8, 5))).labelled_by(label.id)
}

/// Two quiet buttons side by side across the pane, or one above the other when a label is wider than
/// half of it. Returns the one pressed.
pub(crate) fn button_pair(ui: &mut Ui, look: &Look, labels: [&str; 2]) -> Option<usize> {
    const GAP: f32 = 6.0;
    let half = ((ui.available_width() - GAP) / 2.0).max(40.0);
    let padding = 2.0 * ui.spacing().button_padding.x + 8.0;
    let widest = labels
        .iter()
        .map(|label| ui.painter().layout_no_wrap((*label).to_string(), semibold(12.5), Color32::PLACEHOLDER).size().x)
        .fold(0.0, f32::max);
    let stacked = widest + padding > half;
    let width = if stacked { ui.available_width() } else { half };
    let layout = if stacked { egui::Layout::top_down(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Center) };
    let size = vec2(ui.available_width(), 28.0);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        let mut pressed = None;
        for (i, label) in labels.into_iter().enumerate() {
            if quiet_button(ui, look, label, width, 28.0).clicked() {
                pressed = Some(i);
            }
        }
        pressed
    })
    .inner
}

/// A pane's tabs in one rounded track, `(value, label)` each; they take further lines when their
/// whole labels need them. Returns the one pressed.
pub(crate) fn tabs<'a>(ui: &mut Ui, look: &Look, current: &str, items: &[(&'a str, &str)]) -> Option<&'a str> {
    const PAD: f32 = 3.0;
    const HEIGHT: f32 = 26.0;
    const LABEL_PAD: f32 = 8.0;
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let room = (ui.available_width() - 2.0 * PAD).max(20.0);
    let needs = |label: &str| {
        let text = ui.painter().layout_no_wrap(label.to_string(), semibold(12.5), Color32::PLACEHOLDER);
        (text.size().x + 2.0 * LABEL_PAD).min(room)
    };
    let mut lines: Vec<Vec<(&'a str, &str, f32)>> = vec![Vec::new()];
    let mut used = 0.0;
    for (value, label) in items {
        let need = needs(label);
        if used > 0.0 && used + need > room {
            lines.push(Vec::new());
            used = 0.0;
        }
        used += need;
        if let Some(line) = lines.last_mut() {
            line.push((value, label, need));
        }
    }
    let (track, _) = ui.allocate_exact_size(vec2(room + 2.0 * PAD, HEIGHT * lines.len() as f32 + 2.0 * PAD), Sense::hover());
    ui.painter().rect_filled(track, RADIUS + PAD, ndl(control_fills(p)[0]));
    let mut picked = None;
    for (row, line) in lines.iter().enumerate() {
        let spare = (room - line.iter().map(|(_, _, need)| need).sum::<f32>()) / line.len().max(1) as f32;
        let mut inset = PAD;
        for (value, label, need) in line {
            let size = vec2(need + spare, HEIGHT);
            let top = track.top() + PAD + HEIGHT * row as f32;
            let at = egui::Rect::from_min_size(egui::pos2(crate::rtl::lead_left(rtl, track, inset, size.x), top), size);
            inset += size.x;
            let r = ui.interact(at, ui.make_persistent_id(("pane_tab", *value)), Sense::click());
            let selected = current == *value;
            r.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, *label));
            if selected {
                ui.painter().rect_filled(at, RADIUS, ndl(selected_fill(p)));
            } else if r.hovered() {
                ui.painter().rect_filled(at, RADIUS, ndl(control_fills(p)[1]));
            }
            focus_ring(ui, look, at, &r);
            let ink = ndl(if selected { p.accent_text } else { p.text_secondary });
            let font = if selected { semibold(12.5) } else { regular(12.5) };
            let mut job = egui::text::LayoutJob::simple_singleline((*label).to_string(), font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width((size.x - LABEL_PAD).max(10.0));
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(at.center() - galley.size() / 2.0, galley, ink);
            if r.clicked() && !selected {
                picked = Some(*value);
            }
        }
    }
    picked
}

/// A row of a list: its name on one line and a small `mark` at the end. The chosen one is tinted.
pub(crate) fn list_row(ui: &mut Ui, look: &Look, name: &str, mark: &str, selected: bool) -> Response {
    const PAD: f32 = 8.0;
    const MARK: f32 = 16.0;
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    row_fill(ui, look, rect, &r, selected);
    let ink = ndl(if selected { p.accent_text } else { p.text_primary });
    let font = if selected { semibold(12.5) } else { regular(12.5) };
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 3.0 * PAD - MARK).max(20.0));
    let galley = ui.painter().layout_job(job);
    text_at(ui, rtl, rect, PAD, rect.center().y - galley.size().y / 2.0, galley);
    let at = egui::Rect::from_min_size(egui::pos2(crate::rtl::lead_left(!rtl, rect, PAD, MARK), rect.top()), vec2(MARK, rect.height()));
    let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
    let text = egui::RichText::new(mark).font(regular(12.0)).color(ndl(p.text_secondary));
    ui.new_child(egui::UiBuilder::new().max_rect(at).layout(layout)).add(egui::Label::new(text).selectable(false));
    r
}

/// A card that is one button with `text`, laid out over as many lines as it needs.
pub(crate) fn text_card(ui: &mut Ui, look: &Look, mut text: egui::text::LayoutJob) -> Response {
    let rtl = crate::rtl::flows(ui);
    let width = ui.available_width();
    text.wrap.max_width = (width - 2.0 * CARD_PAD).max(20.0);
    let name = text.text.clone();
    let galley = ui.painter().layout_job(text);
    let (rect, r) = ui.allocate_exact_size(vec2(width, galley.size().y + 2.0 * CARD_PAD), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    card_fill(ui, look, rect, &r);
    text_at(ui, rtl, rect, CARD_PAD, rect.top() + CARD_PAD, galley);
    r
}

/// A page's picture over its number, `size` big and in the middle of the pane; the chosen one is
/// tinted. `picture` gives the texture, and is asked only for one in view.
pub(crate) fn page_tile(
    ui: &mut Ui,
    look: &Look,
    (name, number): (&str, &str),
    size: egui::Vec2,
    selected: bool,
    picture: impl FnOnce(&egui::Context) -> Option<egui::TextureId>,
) -> Response {
    const PAD: f32 = 8.0;
    const NUMBER: f32 = 20.0;
    let p = &look.palette;
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), size.y + PAD + NUMBER), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    row_fill(ui, look, rect, &r, selected);
    let at = egui::Rect::from_min_size(egui::pos2(rect.center().x - size.x / 2.0, rect.top() + PAD), size);
    ui.painter().rect_filled(at.expand(1.0), 1.0, ndl(p.border_subtle));
    match picture(ui.ctx()) {
        Some(texture) => {
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(texture, at, whole, Color32::WHITE);
        }
        None => {
            ui.painter().rect_filled(at, 0.0, ndl(control_fills(p)[0]));
        }
    }
    let ink = ndl(if selected { p.accent_text } else { p.text_secondary });
    let galley = ui.painter().layout_no_wrap(number.to_string(), if selected { semibold(12.0) } else { regular(12.0) }, ink);
    let middle = egui::pos2(rect.center().x, rect.bottom() - NUMBER / 2.0);
    ui.painter().galley(middle - galley.size() / 2.0, galley, ink);
    r
}

/// Paints a list row's fill: tinted when chosen, a step off the panel under the pointer.
fn row_fill(ui: &Ui, look: &Look, rect: egui::Rect, r: &Response, selected: bool) {
    let p = &look.palette;
    if selected {
        ui.painter().rect_filled(rect, RADIUS, ndl(p.accent_subtle));
    } else if r.hovered() {
        ui.painter().rect_filled(rect, RADIUS, ndl(control_fills(p)[0]));
    }
    focus_ring(ui, look, rect, r);
}

fn focus_ring(ui: &Ui, look: &Look, rect: egui::Rect, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect, RADIUS, egui::Stroke::new(1.5, ndl(look.palette.border_focus)), egui::StrokeKind::Inside);
    }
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

/// One finding: what it says, how to put it right and, where there is one, its action. A press on
/// the card goes to the text (`Some(None)`), one on the action also runs it (`Some(Some(action))`).
fn card(ui: &mut Ui, look: &Look, finding: &Value, (message, fix): (String, Option<String>)) -> Option<Option<Value>> {
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let width = ui.available_width();
    let inner = (width - 2.0 * CARD_PAD).max(20.0);
    let text = ui.painter().layout(message.clone(), regular(12.5), ndl(p.text_primary), inner);
    let fix = fix.map(|fix| ui.painter().layout(fix, regular(11.5), ndl(p.text_secondary), inner));
    let action = finding.get("action").filter(|a| a.is_object()).and_then(|a| Some((a, a["label"].as_str()?)));
    let action_height = 26.0;

    let mut height = 2.0 * CARD_PAD + text.size().y;
    height += fix.as_ref().map_or(0.0, |g| g.size().y + 3.0);
    height += action.map_or(0.0, |_| action_height + 8.0);
    let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &message));
    card_fill(ui, look, rect, &r);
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

/// What was asked of a [`clip_card`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipAsked {
    Use,
    Remove,
}

/// A card that is one button, its text cut at three lines, with a cross to take it out of the
/// list, named `remove`.
pub(crate) fn clip_card(ui: &mut Ui, look: &Look, text: &str, remove: &str) -> Option<ClipAsked> {
    const CROSS: f32 = 26.0;
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let width = ui.available_width();
    let format = egui::TextFormat { font_id: regular(12.5), color: ndl(p.text_primary), ..Default::default() };
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), format);
    job.wrap.max_width = (width - CARD_PAD - CROSS - 10.0).max(20.0);
    job.wrap.max_rows = 3;
    let galley = ui.painter().layout_job(job);
    let size = vec2(width, (galley.size().y + 2.0 * CARD_PAD).max(CROSS + 10.0));
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    card_fill(ui, look, rect, &r);
    let top = rect.center().y - galley.size().y / 2.0;
    text_at(ui, rtl, rect, CARD_PAD, top, galley);

    let inside = rect.shrink2(vec2(5.0, 0.0));
    let x = icon_button_in(ui, look, "close", remove, CROSS, inside, rect.top() + 5.0);
    if x.clicked() {
        return Some(ClipAsked::Remove);
    }
    r.clicked().then_some(ClipAsked::Use)
}

/// A card that is one button, its text on one line, with a menu button (named `more`) at its end.
/// Returns the card and the menu button.
pub(crate) fn menu_card(ui: &mut Ui, look: &Look, text: &str, more: &str) -> (Response, Response) {
    const MORE: f32 = 26.0;
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    card_fill(ui, look, rect, &r);
    let format = egui::TextFormat { font_id: semibold(12.5), color: ndl(p.text_primary), ..Default::default() };
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), format);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - CARD_PAD - MORE - 10.0).max(20.0));
    let galley = ui.painter().layout_job(job);
    text_at(ui, rtl, rect, CARD_PAD, rect.center().y - galley.size().y / 2.0, galley);
    let more = icon_button_in(ui, look, "chevron-down", more, MORE, rect.shrink2(vec2(5.0, 0.0)), rect.top() + 5.0);
    (r, more)
}

/// A button that opens a menu and shows what is chosen now: `paint` draws it in the room beside
/// the chevron. `name` is what it is called.
pub(crate) fn preview_button(ui: &mut Ui, look: &Look, name: &str, paint: impl FnOnce(&egui::Painter, egui::Rect)) -> Response {
    let rtl = crate::rtl::flows(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(76.0, 28.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    card_fill(ui, look, rect, &r);
    let size = vec2(40.0, 18.0);
    let at = egui::Rect::from_min_size(egui::pos2(crate::rtl::lead_left(rtl, rect, 6.0, size.x), rect.center().y - size.y / 2.0), size);
    paint(ui.painter(), at);
    icon_at(ui, !rtl, rect, 6.0, rect.center().y, "chevron-down", ndl(look.palette.text_secondary));
    r
}

/// Paints a card that is a button: its fill says whether it is hovered or pressed, and a ring
/// that it has the keyboard.
fn card_fill(ui: &Ui, look: &Look, rect: egui::Rect, r: &Response) {
    let p = &look.palette;
    let [rest, hover, pressed] = control_fills(p).map(ndl);
    let fill = if r.is_pointer_button_down_on() {
        pressed
    } else if r.hovered() {
        hover
    } else {
        rest
    };
    ui.painter().rect_filled(rect, RADIUS, fill);
    focus_ring(ui, look, rect, r);
}

/// A flat square button of `side` pt with NDL's icon `name`, at the end of the room left in `ui`
/// and `top` down, over what is laid out there: it takes no room. `label` is its name and tooltip.
pub(crate) fn icon_button(ui: &mut Ui, look: &Look, name: &str, label: &str, side: f32, top: f32) -> Response {
    let row = ui.available_rect_before_wrap();
    icon_button_in(ui, look, name, label, side, row, top)
}

fn icon_button_in(ui: &mut Ui, look: &Look, name: &str, label: &str, side: f32, row: egui::Rect, top: f32) -> Response {
    let p = &look.palette;
    let rtl = crate::rtl::flows(ui);
    let left = crate::rtl::lead_left(!rtl, row, 0.0, side);
    let at = egui::Rect::from_min_size(egui::pos2(left, top), egui::Vec2::splat(side));
    let id = ui.next_auto_id().with(name);
    ui.skip_ahead_auto_ids(1);
    let r = ui.interact(at, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(at, 6.0, ndl(p.surface_panel));
    }
    icon_at(ui, rtl, at, (side - 16.0) / 2.0, at.center().y, name, ndl(p.text_secondary));
    r.on_hover_text(label)
}
