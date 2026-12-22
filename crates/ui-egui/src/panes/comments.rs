use nodalia_theme::office::Look;
use nodalia_theme::office_chrome;

use super::{BTreeMap, StoryRef, Tokens, Ui, Value, WordApp, json, regular, semibold, vec2};
use crate::pane_parts::{BUTTON_HEIGHT, filled_card, icon_button};
use crate::theme::ndl;

/// Draws the Comments pane: New Comment, then a card per comment with its text, its actions and
/// the replies to it.
pub(super) fn comments(app: &mut WordApp, ui: &mut Ui) {
    let look = crate::backstage::look(ui);
    let new = office_chrome::primary_button(&look.palette, tl!("New Comment")).wrap_mode(egui::TextWrapMode::Truncate);
    let enabled = crate::widgets::enabled(app, "review.newComment");
    let new = ui.add_enabled_ui(enabled, |ui| ui.add_sized(vec2(ui.available_width(), BUTTON_HEIGHT), new)).inner;
    if new.clicked() {
        let _ = app.run("review.newComment", json!({"text": ""}));
    }
    ui.add_space(6.0);
    let list = app.session.run("review.comments", &json!({})).unwrap_or_default();
    let list = list.as_array().cloned().unwrap_or_default();
    let id = |c: &Value| c.get("id").and_then(Value::as_u64).unwrap_or(0);
    // A reply whose comment is gone stands on its own.
    let parent = |c: &Value| c.get("parent").and_then(Value::as_u64).filter(|p| list.iter().any(|c| id(c) == *p));
    egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for c in list.iter().filter(|c| parent(c).is_none()) {
            filled_card(ui, &look, |ui| {
                // The text is part of the card until it is being written in.
                ui.visuals_mut().text_edit_bg_color = Some(egui::Color32::TRANSPARENT);
                comment(app, ui, &look, c, false);
                for reply in list.iter().filter(|r| parent(r) == Some(id(c))) {
                    ui.add_space(4.0);
                    let mut inset = egui::Margin::ZERO;
                    *(if crate::rtl::flows(ui) { &mut inset.right } else { &mut inset.left }) = REPLY_INDENT;
                    egui::Frame::NONE.inner_margin(inset).show(ui, |ui| comment(app, ui, &look, reply, true));
                }
                reply_field(app, ui, id(c));
            });
        }
    });
}

/// How far in from its comment a reply starts.
const REPLY_INDENT: i8 = 14;
/// The room a text field keeps at each side of its text.
const FIELD_MARGIN: i8 = 8;
/// The side of the bin that deletes a comment.
const BIN: f32 = 24.0;

/// One comment or reply: who and when, its text (editable, one undo step per edit, like the
/// balloons) and what can be done with it. Going to the text, replying and resolving are the
/// thread's, so only its first comment has them.
fn comment(app: &mut WordApp, ui: &mut Ui, look: &Look, c: &Value, reply: bool) {
    let id = c.get("id").and_then(Value::as_u64).unwrap_or(0);
    let resolved = c.get("resolved").and_then(Value::as_bool).unwrap_or(false);
    let when = u32::try_from(id).ok().and_then(|i| app.session.doc.comments.get(&i)).map(crate::local_time::comment_time).unwrap_or_default();
    let top = ui.cursor().top();
    // The name and the date leave room for the bin at the end of their row.
    let room = (ui.available_width() - BIN).max(40.0);
    let remove = icon_button(ui, look, "delete", tl!("Delete"), BIN, top - 3.0);
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(room);
        ui.label(egui::RichText::new(c.get("author").and_then(Value::as_str).unwrap_or("")).font(semibold(12.5)));
        ui.label(egui::RichText::new(when).font(regular(11.5)).color(ndl(look.palette.text_secondary)));
        if resolved && !reply {
            ui.label(egui::RichText::new(tl!("Resolved")).font(semibold(11.5)).color(ndl(look.palette.status_success_fg)));
        }
    });
    // The field's own margin goes into the card's, so its text lines up with the name.
    let out = egui::Margin::symmetric(-FIELD_MARGIN, 0);
    egui::Frame::NONE.inner_margin(out).show(ui, |ui| comment_editor(app, ui, id as u32, None, false));
    if !reply {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tl!("Go to")).clicked()
                && let Some(a) = c.get("anchor").filter(|a| !a.is_null())
            {
                let _ = app.run("caret.set", json!({"pos": a}));
            }
            if ui.button(tl!("Reply")).clicked() {
                let [open, focus] = reply_keys(app, id);
                ui.data_mut(|d| {
                    d.insert_temp(open, true);
                    d.insert_temp(focus, true);
                });
            }
            if ui.button(if resolved { tl!("Reopen") } else { tl!("Resolve") }).clicked() {
                let _ = app.run("review.resolveComment", json!({"id": id}));
            }
        });
    }
    if remove.clicked() {
        let _ = app.run("review.deleteComment", json!({"id": id}));
    }
}

/// Where the pane remembers that comment `id`'s reply field is open, and that it takes the
/// keyboard. Comment ids are the document's own; another window's document has the same ones.
fn reply_keys(app: &WordApp, id: u64) -> [egui::Id; 2] {
    let document = app.session.document_id();
    [egui::Id::unique(("comment_reply_open", document, id)), egui::Id::unique(("comment_reply_focus", document, id))]
}

/// The field for a reply to comment `id`, at the end of its card, once Reply was pressed.
fn reply_field(app: &mut WordApp, ui: &mut Ui, id: u64) {
    let [open, focus] = reply_keys(app, id);
    if !ui.data(|d| d.get_temp::<bool>(open)).unwrap_or(false) {
        return;
    }
    let focus = ui.data_mut(|d| d.remove_temp::<bool>(focus)).unwrap_or(false);
    ui.visuals_mut().text_edit_bg_color = Some(Tokens::get(ui.ctx()).panel);
    if reply_editor(app, ui, id as u32, None, focus) {
        ui.data_mut(|d| d.remove::<bool>(open));
    }
}

/// What has been typed in comment and reply fields but not yet written to the document (#1348).
/// Drafts belong to one document ([`Session::document_id`](letra_engine::Session::document_id)):
/// when another document replaces it they are dropped, so a comment there with the same id never
/// shows them. A draft is removed only once its command succeeds; a refused edit keeps it.
#[derive(Default)]
pub(crate) struct CommentDrafts {
    document: u64,
    edits: BTreeMap<u32, String>,
    replies: BTreeMap<u32, String>,
}

impl CommentDrafts {
    /// The drafts for `document`, dropping any left from another one.
    fn of(&mut self, document: u64) -> &mut Self {
        if self.document != document {
            self.edits.clear();
            self.replies.clear();
            self.document = document;
        }
        self
    }

    /// Nothing typed and not yet written.
    pub(crate) fn is_empty(&self) -> bool {
        self.edits.is_empty() && self.replies.is_empty()
    }
}

/// The pending draft of comment `id`'s text in the open document, if any.
#[cfg(test)]
pub(crate) fn comment_draft(app: &WordApp, id: u32) -> Option<String> {
    let d = &app.comment_drafts;
    if d.document == app.session.document_id() { d.edits.get(&id).cloned() } else { None }
}

/// Whether the open document has a comment or reply draft not yet written to it (typed, or
/// kept after the document refused it): closing the page would lose it.
pub(crate) fn has_comment_drafts(app: &WordApp) -> bool {
    let d = &app.comment_drafts;
    d.document == app.session.document_id() && !(d.edits.is_empty() && d.replies.is_empty())
}

fn drafts(app: &mut WordApp) -> &mut CommentDrafts {
    let document = app.session.document_id();
    app.comment_drafts.of(document)
}

/// A comment's text, editable in place (the Comments pane and the balloons). Typing stays in a
/// draft until the field loses focus; then [`commit_comment`] writes it back with one
/// `review.editComment`, so each editing session is one undo step.
pub(crate) fn comment_editor(app: &mut WordApp, ui: &mut Ui, id: u32, font: Option<egui::FontId>, focus: bool) {
    let Some(part) = app.session.doc.comments.get(&id).map(|c| c.part) else { return };
    let draft = drafts(app).edits.get(&id).cloned();
    let mut text = draft.unwrap_or_else(|| app.session.doc.plain_text(StoryRef::Part(part)));
    // Read-only where comments can't change (a protected document), so nothing is typed in vain.
    let editable = crate::widgets::enabled(app, "review.editComment");
    let field = field_id(app, ui, "comment_edit", id);
    let mut edit = egui::TextEdit::multiline(&mut text)
        .id(field)
        .interactive(editable)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .hint_text(tl!("Add a comment"));
    if let Some(f) = &font {
        edit = edit.font(f.clone());
    }
    let r = capped_field(ui, field.with("scroll"), font.as_ref(), edit);
    if focus {
        r.request_focus();
    }
    if r.changed() {
        drafts(app).edits.insert(id, text);
    }
    if r.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Escape throws the draft away: the field shows the comment's text again.
            drafts(app).edits.remove(&id);
        } else {
            // A refusal is on the status line, and the draft stays in the field.
            let _ = commit_comment(app, id);
        }
    }
}

/// Lines of a comment's text that its card or balloon shows; longer text scrolls in its field and
/// is cut off in a balloon that isn't selected (#3382).
pub(crate) const COMMENT_ROWS: usize = 10;

/// The height a text field's frame and padding add to its text, in points.
const FIELD_FRAME: f32 = 4.0;

/// A comment or reply field at most [`COMMENT_ROWS`] lines tall. Longer text scrolls inside it,
/// and the field keeps its caret in view.
fn capped_field(ui: &mut Ui, scroll_id: egui::Id, font: Option<&egui::FontId>, edit: egui::TextEdit<'_>) -> egui::Response {
    let font = font.cloned().unwrap_or_else(|| egui::FontSelection::Default.resolve(ui.style()));
    let row = ui.fonts_mut(|f| f.row_height(&font));
    let max = row * COMMENT_ROWS as f32 + FIELD_FRAME;
    egui::ScrollArea::vertical().id_salt(scroll_id).max_height(max).auto_shrink([false, true]).show(ui, |ui| ui.add(edit)).inner
}

/// A comment field's widget id, per document: egui's own state for the field (its cursor, undo
/// history and scroll position) never carries over to another document's comment with the same id.
fn field_id(app: &WordApp, ui: &Ui, kind: &str, id: u32) -> egui::Id {
    ui.scope_id().with((kind, app.session.document_id(), id))
}

/// Write a comment's draft text back, when it has one that differs from the comment. The draft
/// is dropped once written (or when there is nothing to write); a refused edit keeps it.
pub(crate) fn commit_comment(app: &mut WordApp, id: u32) -> Result<(), String> {
    let Some(text) = drafts(app).edits.get(&id).cloned() else { return Ok(()) };
    if let Some(part) = app.session.doc.comments.get(&id).map(|c| c.part)
        && text != app.session.doc.plain_text(StoryRef::Part(part))
    {
        app.run("review.editComment", json!({"id": id, "text": text}))?;
    }
    drafts(app).edits.remove(&id);
    Ok(())
}

/// The comment a reply to `id` answers: replies to a reply join its thread.
fn thread_root(app: &WordApp, id: u32) -> u32 {
    match app.session.doc.comments.get(&id).and_then(|c| c.parent) {
        Some(p) if app.session.doc.comments.contains_key(&p) => p,
        _ => id,
    }
}

/// A field for replying to a comment. When it loses focus a non-empty reply is posted with
/// `review.reply`; returns true when the field is done (posted or left empty). A refused reply
/// keeps the field open with its text.
pub(crate) fn reply_editor(app: &mut WordApp, ui: &mut Ui, id: u32, font: Option<egui::FontId>, focus: bool) -> bool {
    let mut text = drafts(app).replies.get(&id).cloned().unwrap_or_default();
    let editable = crate::widgets::enabled(app, "review.reply");
    let field = field_id(app, ui, "comment_reply", id);
    let mut edit = egui::TextEdit::multiline(&mut text)
        .id(field)
        .interactive(editable)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .hint_text(tl!("Write a reply"));
    if let Some(f) = &font {
        edit = edit.font(f.clone());
    }
    let r = capped_field(ui, field.with("scroll"), font.as_ref(), edit);
    if focus {
        r.request_focus();
    }
    if r.changed() {
        drafts(app).replies.insert(id, text);
    }
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        // Escape throws the reply away and closes the field.
        drafts(app).replies.remove(&id);
        return true;
    }
    r.lost_focus() && commit_reply(app, id).is_ok()
}

/// Post a pending reply draft to comment `id` (nothing when there is none or it is blank). The
/// draft is dropped once posted; a refused reply keeps it.
pub(crate) fn commit_reply(app: &mut WordApp, id: u32) -> Result<(), String> {
    let Some(text) = drafts(app).replies.get(&id).cloned() else { return Ok(()) };
    if !text.trim().is_empty() && app.session.doc.comments.contains_key(&id) {
        let root = thread_root(app, id);
        app.run("review.reply", json!({"id": root, "text": text.trim_end()}))?;
    }
    drafts(app).replies.remove(&id);
    Ok(())
}

/// Write every pending comment and reply draft to the document, so a save has them and a close,
/// New or Open sees them as unsaved changes (#1348). Every draft is tried; the first refusal is
/// returned (and is on the status line), and refused drafts stay.
pub(crate) fn flush_comment_drafts(app: &mut WordApp) -> Result<(), String> {
    let (edits, replies): (Vec<u32>, Vec<u32>) = {
        let d = drafts(app);
        (d.edits.keys().copied().collect(), d.replies.keys().copied().collect())
    };
    let mut first = Ok(());
    for id in edits {
        let r = commit_comment(app, id);
        if first.is_ok() {
            first = r;
        }
    }
    for id in replies {
        let r = commit_reply(app, id);
        if first.is_ok() {
            first = r;
        }
    }
    first
}
