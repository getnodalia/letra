// SPDX-License-Identifier: MIT OR Apache-2.0
//! File copies have no local save target. A cloud file name must never become an OS path.
use crate::WordApp;
use egui::Ui;
use serde_json::json;

fn read_copy(app: &mut WordApp, name: &str, data: &[u8]) -> Result<(), String> {
    let doc = letra_engine::io::open_bytes(name, data)?;
    app.session.add_document(doc);
    app.session.file_name = Some(name.to_string());
    app.session.dirty = true;
    app.sync_document();
    Ok(())
}

fn write_copy(app: &WordApp, name: &str) -> Result<Vec<u8>, String> {
    let options = letra_engine::cmd::file::export_options(&app.session, &json!({}));
    let password = app.session.password.as_ref().map(letra_engine::io::Password::as_str);
    letra_engine::io::save_bytes_with(name, &app.session.doc, password, &options)
}

pub(super) fn open(app: &mut WordApp, ui: &mut Ui) -> bool {
    let lang = crate::i18n::current().code();
    nodalia_cloud_ui::copies::open_copy(ui, "letra", lang, "docx", |name, bytes| read_copy(app, name, bytes))
}

pub(super) fn save(app: &WordApp, ui: &mut Ui) {
    let lang = crate::i18n::current().code();
    nodalia_cloud_ui::copies::save_copy(ui, "letra", lang, "docx", |name| write_copy(app, name));
}

#[test]
fn cloud_copy_preserves_the_original_and_never_adopts_a_path() -> Result<(), String> {
    let doc = letra_doc::Document::from_text("Informe");
    let mut app = WordApp::new(letra_engine::Session::new(doc), crate::Services::default());
    app.session.dirty = true;
    let original = app.session.document_id();
    let data = write_copy(&app, "Informe.docx")?;
    assert!(app.session.dirty);
    assert_eq!(app.session.document_id(), original);
    read_copy(&mut app, "Informe.docx", &data)?;
    assert_ne!(app.session.document_id(), original);
    assert!(app.session.is_open(original));
    assert!(app.session.path.is_none());
    assert_eq!(app.session.doc.word_count(), 1);
    Ok(())
}
