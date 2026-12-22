//! The Accessibility pane (the checker's findings, grouped, each a jump and maybe a fix) and the
//! Alt Text pane (the selected object's or table's alternative text).

use egui::Ui;
use letra_doc::Pos;
use serde_json::{Value, json};

use crate::WordApp;
use crate::pane_parts::{groups, in_order};

/// Review › Check Accessibility: the findings for the document as it is now.
pub fn accessibility(app: &mut WordApp, ui: &mut Ui) {
    let issues = issues(app, ui);
    let look = crate::backstage::look(ui);
    if issues.is_empty() {
        in_order(ui, &look, tl!("No accessibility issues found."));
        return;
    }
    let all: Vec<&Value> = issues.iter().collect();
    let pressed =
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| groups(ui, &look, "a11y", &all, |i| (message(i), fix_text(i)))).inner;
    if let Some((issue, action)) = pressed {
        go_to(app, &issue);
        if let Some(a) = action
            && let Some(cmd) = a["command"].as_str()
        {
            let _ = app.run(cmd, a.get("params").cloned().unwrap_or_else(|| json!({})));
        }
    }
}

/// What an issue says, in the interface language. The engine's `issue` is English for scripts.
fn message(i: &Value) -> String {
    let arg = |k: &str| i["args"][k].as_str().map(str::to_string).or_else(|| i["args"][k].as_u64().map(|n| n.to_string())).unwrap_or_default();
    let with = |t: &str, pairs: &[(&str, &str)]| crate::i18n::fmt(t, pairs);
    match i["rule"].as_str().unwrap_or("") {
        "altText" if i["what"] == "chart" => tl!("Chart or diagram has no alternative text").into(),
        "altText" => tl!("Missing alternative text").into(),
        "floating" => tl!("Object isn't in line with text, so its reading order is unclear").into(),
        "headingOrder" => with(tl!("Heading {level} follows Heading {after}"), &[("level", &arg("level")), ("after", &arg("after"))]),
        "linkText" => tl!("Link text \"click here\" isn't descriptive").into(),
        "docTitle" => tl!("The document has no title in its properties").into(),
        "blankParagraphs" => with(tl!("{n} empty paragraphs in a row"), &[("n", &arg("n"))]),
        "contrast" => with(tl!("Text is hard to read: contrast {ratio}:1, {need}:1 needed"), &[("ratio", &arg("ratio")), ("need", &arg("need"))]),
        "tableAltText" => tl!("Table has no alternative text").into(),
        "tableHeader" => tl!("Table has no header row").into(),
        "blankRow" => with(tl!("Row {n} of a table is empty: it looks like spacing"), &[("n", &arg("n"))]),
        "blankColumn" => with(tl!("Column {n} of a table is empty: it looks like spacing"), &[("n", &arg("n"))]),
        "mergedCells" => tl!("Table has merged cells, which screen readers can lose track of").into(),
        _ => i["issue"].as_str().unwrap_or("").to_string(),
    }
}

/// How to put an issue right, in the interface language and without the command names that the
/// engine's `fix` gives scripts.
fn fix_text(i: &Value) -> Option<String> {
    Some(
        match i["rule"].as_str()? {
            "altText" => tl!("Describe it in the Alt Text pane, or mark it as decorative"),
            "floating" => tl!("Place it in line with text with Layout > Wrap Text"),
            "headingOrder" => tl!("Use the next level down, so the outline has no gap"),
            "linkText" => tl!("Say where the link goes"),
            "docTitle" => tl!("Set it in File > Info"),
            "blankParagraphs" => tl!("Use the spacing before or after a paragraph, or a page break"),
            "contrast" => tl!("Use a darker or lighter text colour, or change the shading behind it"),
            "tableAltText" => tl!("Give it a title or a description in the Alt Text pane"),
            "tableHeader" => tl!("Repeat the first row as a header row"),
            "blankRow" => tl!("Delete the row and use cell margins or spacing instead"),
            "blankColumn" => tl!("Delete the column and use cell margins instead"),
            "mergedCells" => tl!("Split the merged cells with Table Layout > Merge"),
            _ => return i["fix"].as_str().map(str::to_string),
        }
        .to_string(),
    )
}

/// The checker's findings, kept until the document changes.
fn issues(app: &mut WordApp, ui: &Ui) -> Vec<Value> {
    let key = egui::Id::unique("a11y_issues");
    let stamp = (app.session.document_id(), app.session.rev());
    if let Some((s, v)) = ui.data(|d| d.get_temp::<((u64, u64), Vec<Value>)>(key))
        && s == stamp
    {
        return v;
    }
    let v = letra_engine::cmd::accessibility::check(&app.session.doc);
    ui.data_mut(|d| d.insert_temp(key, (stamp, v.clone())));
    v
}

/// Select the object an issue is about, or put the caret where it is.
fn go_to(app: &mut WordApp, issue: &Value) {
    if let Some(sel) = issue.get("select").filter(|s| s.is_object()) {
        let _ = app.run("select.range", sel.clone());
    } else if let Some(pos) = issue.get("pos").filter(|p| p.is_object()) {
        let _ = app.run("caret.set", json!({"pos": pos}));
    }
    app.canvas.want_focus = true;
}

/// Alt Text: the selected picture's, shape's, chart's or group's description and decorative mark,
/// or the title and description of the table the caret is in.
pub fn alt_text(app: &mut WordApp, ui: &mut Ui) {
    if let Some((pos, obj)) = letra_engine::cmd::objects::selected(&app.session) {
        let decorative = obj.is_decorative();
        ui.label(egui::RichText::new(tl!("Describe what this object shows, for people who can't see it.")).weak());
        ui.add_space(4.0);
        let label = ui.label(tl!("Description:"));
        if let Some(text) = draft_box(ui, ("alt_obj", &pos), label.id, obj.alt_text(), !decorative, true)
            && still_selected(app, &pos)
        {
            let _ = app.run("object.altText", json!({"text": text}));
        }
        ui.add_space(6.0);
        let mut d = decorative;
        if ui.checkbox(&mut d, tl!("Mark as decorative")).changed() {
            let _ = app.run("object.altText", json!({"decorative": d}));
        }
        ui.label(egui::RichText::new(tl!("Decorative objects only add visual interest: screen readers skip them.")).small().weak());
        return;
    }
    let focus = app.session.sel.focus.clone();
    let table = focus
        .path
        .cell()
        .and_then(|(tp, _, _)| app.session.doc.table(focus.story, &tp).map(|t| (tp, t.props.caption.clone(), t.props.description.clone())));
    if let Some((tp, caption, description)) = table {
        ui.label(egui::RichText::new(tl!("Describe what this table shows, for people who can't see it.")).weak());
        ui.add_space(4.0);
        let label = ui.label(tl!("Title:"));
        if let Some(t) = draft_box(ui, ("alt_table_title", &tp), label.id, caption.as_deref().unwrap_or(""), true, false) {
            let _ = app.run("table.altText", json!({"title": t}));
        }
        ui.add_space(4.0);
        let label = ui.label(tl!("Description:"));
        if let Some(t) = draft_box(ui, ("alt_table_text", &tp), label.id, description.as_deref().unwrap_or(""), true, true) {
            let _ = app.run("table.altText", json!({"text": t}));
        }
        return;
    }
    ui.label(egui::RichText::new(tl!("Select a picture, shape, chart or table to describe it.")).weak());
}

fn still_selected(app: &WordApp, pos: &Pos) -> bool {
    letra_engine::cmd::objects::selected(&app.session).is_some_and(|(p, _)| &p == pos)
}

/// A text box editing `current`; the draft lives in egui memory while it has focus (frame-local
/// buffers lose keystrokes). Returns the new text when editing ends with a change.
fn draft_box(
    ui: &mut Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    label: egui::Id,
    current: &str,
    enabled: bool,
    multiline: bool,
) -> Option<String> {
    let key = egui::Id::unique(key);
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(|| current.to_string());
    let edit = if multiline { egui::TextEdit::multiline(&mut text).desired_rows(5) } else { egui::TextEdit::singleline(&mut text) };
    let r = ui.add_enabled(enabled, edit.desired_width(f32::INFINITY)).labelled_by(label);
    if r.changed() {
        ui.data_mut(|d| d.insert_temp(key, text.clone()));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(key));
        return (text != current).then_some(text);
    }
    if !r.has_focus() {
        ui.data_mut(|d| d.remove::<String>(key));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn harness(app: WordApp, pane: fn(&mut WordApp, &mut Ui)) -> egui_kittest::Harness<'static, WordApp> {
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 400.0)).build_ui_state(
            move |ui, app: &mut WordApp| {
                if fonts {
                    pane(app, ui);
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

    #[test]
    fn object_description_is_named_commits_and_disables_when_decorative() {
        let mut app = WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
        app.run("insert.shape", json!({"kind": "ellipse"})).unwrap();
        let mut h = harness(app, alt_text);
        h.get_by_role_and_label(Role::MultilineTextInput, "Description:").click();
        h.run_steps(2);
        h.get_by_role_and_label(Role::MultilineTextInput, "Description:").type_text("A green circle");
        h.run_steps(2);
        assert_eq!(h.get_by_role_and_label(Role::MultilineTextInput, "Description:").value().as_deref(), Some("A green circle"));
        h.get_by_role_and_label(Role::CheckBox, "Mark as decorative").click();
        h.run_steps(2);
        let (_, object) = letra_engine::cmd::objects::selected(&h.state().session).unwrap();
        assert_eq!(object.alt_text(), "A green circle");
        assert!(object.is_decorative());
        assert!(h.get_by_role_and_label(Role::MultilineTextInput, "Description:").accesskit_node().is_disabled());
    }

    #[test]
    fn table_title_and_description_are_named_and_commit_independently() {
        let mut app = WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
        app.run("insert.table", json!({"rows": 1, "cols": 1})).unwrap();
        let mut h = harness(app, alt_text);
        h.get_by_role_and_label(Role::TextInput, "Title:").click();
        h.run_steps(2);
        h.get_by_role_and_label(Role::TextInput, "Title:").type_text("Prices");
        h.run_steps(2);
        assert_eq!(h.get_by_role_and_label(Role::TextInput, "Title:").value().as_deref(), Some("Prices"));
        h.get_by_role_and_label(Role::MultilineTextInput, "Description:").click();
        h.run_steps(2);
        h.get_by_role_and_label(Role::MultilineTextInput, "Description:").type_text("Prices by year");
        h.run_steps(2);
        assert_eq!(h.get_by_role_and_label(Role::MultilineTextInput, "Description:").value().as_deref(), Some("Prices by year"));
        h.get_by_role_and_label(Role::TextInput, "Title:").click();
        h.run_steps(2);
        let app = h.state();
        let focus = &app.session.sel.focus;
        let (path, _, _) = focus.path.cell().unwrap();
        let table = app.session.doc.table(focus.story, &path).unwrap();
        assert_eq!(table.props.caption.as_deref(), Some("Prices"));
        assert_eq!(table.props.description.as_deref(), Some("Prices by year"));
    }

    /// The pane says how to put an issue right in the person's words, never with a command's
    /// name, and the table's own action opens the pane where it is described.
    #[test]
    fn issues_name_no_commands_and_lead_to_their_fix() {
        let mut app = WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
        app.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
        for issue in letra_engine::cmd::accessibility::check(&app.session.doc) {
            let fix = fix_text(&issue).unwrap_or_default();
            assert!(!fix.is_empty() && !fix.contains('.') && !fix.contains('{'), "{issue}: {fix}");
            assert!(!message(&issue).contains('{'), "{issue}");
        }
        let mut h = harness(app, accessibility);
        assert!(!h.state().session.view.alt_text_pane);
        h.get_by_label("Alt Text").click();
        h.run_steps(2);
        assert!(h.state().session.view.alt_text_pane, "the action opened the Alt Text pane");
    }
}
