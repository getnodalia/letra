use super::{Ui, Value, WordApp, json};
use crate::pane_parts::{ClipAsked, button_pair, clip_card, list_row, note, quiet_button};

/// Items collected by Copy and Cut, newest first; clicking one pastes it at the caret.
pub(super) fn clipboard(app: &mut WordApp, ui: &mut Ui) {
    let look = crate::backstage::look(ui);
    let items: Vec<String> = app.session.clip_history.items().iter().map(|i| i.preview()).collect();
    if items.is_empty() {
        note(ui, &look, tl!("Nothing collected yet. Items you copy or cut appear here."));
        return;
    }
    if let Some(pressed) = button_pair(ui, &look, [tl!("Paste All"), tl!("Clear All")]) {
        let _ = app.run(if pressed == 0 { "edit.pasteAllClipboard" } else { "edit.clearClipboard" }, json!({}));
        app.canvas.want_focus = true;
    }
    ui.add_space(4.0);
    note(ui, &look, tl!("Click an item to paste it."));
    ui.add_space(2.0);
    egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (i, preview) in items.iter().enumerate() {
            let text = if preview.is_empty() { tl!("(picture or object)") } else { preview.as_str() };
            let asked = ui.push_id(i, |ui| clip_card(ui, &look, text, tl!("Delete"))).inner;
            if let Some(asked) = asked {
                let cmd = if asked == ClipAsked::Remove { "edit.deleteClipboardItem" } else { "edit.pasteClipboardItem" };
                let _ = app.run(cmd, json!({"index": i}));
                app.canvas.want_focus = true;
            }
        }
    });
}

pub(super) fn styles(app: &mut WordApp, ui: &mut Ui) {
    let st = app.session.run("format.state", &json!({})).unwrap_or_default();
    let cur = st.get("style").and_then(Value::as_str).unwrap_or("Normal").to_string();
    let current_name = app
        .session
        .doc
        .styles
        .get(&cur)
        .map(crate::i18n::style_name)
        .unwrap_or_else(|| st.get("styleName").and_then(Value::as_str).unwrap_or("").to_string());
    let look = crate::backstage::look(ui);
    note(ui, &look, &crate::i18n::fmt(tl!("Current style: {style}"), &[("style", &current_name)]));
    ui.add_space(4.0);
    if let Some(pressed) = button_pair(ui, &look, [tl!("New Style…"), tl!("Clear")]) {
        if pressed == 0 {
            app.dialog = crate::dialogs::Dialog::open("newStyle", app);
        } else {
            let _ = app.run("format.clear", json!({}));
        }
    }
    let more =
        [(tl!("Update to Match"), "styles.updateToMatch"), (tl!("Manage Styles…"), "styles.manage"), (tl!("Style Inspector"), "styles.inspector")];
    for (label, cmd) in more {
        if quiet_button(ui, &look, label, ui.available_width(), 28.0).clicked() {
            let _ = app.run(cmd, json!({}));
        }
    }
    ui.add_space(4.0);
    // A solid scroll bar takes its own room beside the list instead of floating over the a / ¶ markers.
    // Its handle keeps the text colour: the solid default fills it like a button, white on white here.
    ui.spacing_mut().scroll = egui::style::ScrollStyle { foreground_color: true, ..egui::style::ScrollStyle::solid() };
    ui.visuals_mut().widgets.inactive.fg_stroke.color = crate::theme::ndl(look.palette.text_secondary);
    let seen = ui.scope_id().with("style_seen");
    let moved = ui.data(|d| d.get_temp::<String>(seen)).as_ref() != Some(&cur);
    ui.data_mut(|d| d.insert_temp(seen, cur.clone()));
    let mut list: Vec<(String, String, bool, bool)> = app
        .session
        .doc
        .styles
        .styles
        .iter()
        .filter(|s| !s.hidden && s.kind != letra_doc::StyleKind::Table)
        .map(|s| (s.id.clone(), crate::i18n::style_name(s), s.kind == letra_doc::StyleKind::Character, s.builtin))
        .collect();
    list.sort_by_key(|s| s.1.to_lowercase());
    egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (id, name, is_char, builtin) in list {
            let r = list_row(ui, &look, &name, if is_char { "a" } else { "¶" }, id == cur);
            if moved && id == cur {
                r.scroll_to_me(Some(egui::Align::Center));
            }
            if r.clicked() {
                let _ = app.run("para.style", json!({"style": id}));
                app.canvas.want_focus = true;
            }
            crate::rtl::context_menu(&r, |ui| {
                if ui.button(tl!("Modify…")).clicked() {
                    app.dialog = crate::dialogs::Dialog::modify_style(app, &id);
                    ui.close();
                }
                if ui.button(tl!("Update to Match Selection")).clicked() {
                    let _ = app.run("styles.updateToMatch", json!({"style": id}));
                    app.canvas.want_focus = true;
                    ui.close();
                }
                if ui.add_enabled(!builtin, egui::Button::new(tl!("Delete"))).clicked() {
                    let _ = app.run("styles.delete", json!({"style": id}));
                    app.canvas.want_focus = true;
                    ui.close();
                }
            });
        }
    });
}
