use super::{Content, Pane};
use egui::vec2;
use nodalia_ui::panes::PaneContent;

/// #1902: Clipboard Delete returns focus to the document like paste does.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn clipboard_delete_returns_focus_to_the_document() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("The brwn fox.")), crate::Services::default());
    app.run("review.spelling", serde_json::json!({})).unwrap();
    app.run("select.all", serde_json::json!({})).unwrap();
    app.run("edit.copy", serde_json::json!({})).unwrap();
    assert_eq!(app.session.clip_history.items().len(), 1);
    app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    // Focus the button for real: a bare accesskit click leaves egui focus empty, and an
    // unrelated chrome-click helper would hand focus to the canvas on its own.
    h.get_by_label("Delete").focus();
    h.run_steps(2);
    h.state_mut().canvas.want_focus = false;
    h.get_by_label("Delete").click();
    h.run_steps(4);
    assert!(h.state().canvas.focused, "Delete returns focus to the document");
    assert!(h.state().session.clip_history.items().is_empty(), "the item was deleted");
}

/// F6 past the last pane gives the document the keyboard, and typing reaches it (#1756).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn f6_past_the_last_pane_types_into_the_document() {
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(h.state().canvas.focused);
    let f6 = egui::Event::Key { key: egui::Key::F6, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    for pane in ["Navigation", "Clipboard"] {
        h.input_mut().events.push(f6.clone());
        h.run_steps(2);
        assert!(!h.state().canvas.focused, "F6 moved the keyboard to the {pane} pane");
    }
    h.input_mut().events.push(f6);
    h.run_steps(2);
    assert!(h.state().canvas.focused, "F6 past the last pane returns to the document");
    h.input_mut().events.push(egui::Event::Text("typed".into()));
    h.run_steps(2);
    assert_eq!(h.state().session.doc.plain_text(letra_doc::StoryRef::Body).trim(), "typed");
}

fn pane_harness(app: crate::WordApp) -> egui_kittest::Harness<'static, crate::WordApp> {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

fn press(h: &mut egui_kittest::Harness<'static, crate::WordApp>, key: egui::Key, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.run_steps(2);
}

/// F6 and Shift+F6 with a dialog open leave the keyboard in the dialog: no pane title bar and
/// no document behind it takes it.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn f6_in_an_open_dialog_keeps_focus_there() {
    for panes in [true, false] {
        let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": panes})).unwrap();
        app.run("ui.dialog", serde_json::json!({"name": "replace"})).unwrap();
        let mut h = pane_harness(app);
        let focused = h.ctx.memory(|m| m.focused());
        for shift in [false, true] {
            press(&mut h, egui::Key::F6, if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE });
            assert_eq!(h.ctx.memory(|m| m.focused()), focused, "panes open: {panes}, shift: {shift}");
            assert!(!h.state().canvas.focused && h.state().dialog.is_some(), "panes open: {panes}, shift: {shift}");
        }
    }
}

/// Ctrl and F-key shortcuts run while F6 has put the keyboard on a pane's title bar; a pane's
/// text field keeps Ctrl+H for itself.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn shortcuts_run_while_a_pane_title_bar_has_focus() {
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    press(&mut h, egui::Key::F6, egui::Modifiers::NONE);
    assert!(!h.state().canvas.focused && h.ctx.memory(|m| m.focused()).is_some(), "the title bar has the keyboard");
    press(&mut h, egui::Key::H, egui::Modifiers::COMMAND);
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("replace"), "Ctrl+H opened Replace");
    press(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(h.state().dialog.is_none());

    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused());
    press(&mut h, egui::Key::H, egui::Modifiers::COMMAND);
    assert!(h.state().dialog.is_none(), "the search field keeps Ctrl+H");
}

/// A dialog button with the keyboard keeps Ctrl+Z away from the document behind the dialog.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn shortcuts_stay_out_of_the_document_while_a_dialog_button_has_focus() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    app.run("text.insert", serde_json::json!({"text": "kept"})).unwrap();
    app.run("ui.dialog", serde_json::json!({"name": "wordCount"})).unwrap();
    let mut h = pane_harness(app);
    // Two buttons are labelled Close (the dialog's title bar and its own row); either will do.
    if let Some(close) = h.query_all_by_label("Close").next() {
        close.focus();
    }
    h.run_steps(2);
    assert!(!h.state().canvas.focused, "the document gave up the keyboard");
    assert!(!h.ctx.text_edit_focused() && h.ctx.memory(|m| m.focused()).is_some(), "Close has the keyboard");
    press(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().session.doc.plain_text(letra_doc::StoryRef::Body).trim(), "kept", "Ctrl+Z left the document alone");
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("wordCount"));
}

/// Escape during a pane's title-bar drag cancels the drag and leaves full screen on.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn escape_during_a_pane_drag_keeps_full_screen() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.run("view.fullScreen", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    let title = h.get_by_label_contains("Move Pane: ").rect().center();
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    h.input_mut().events.extend([egui::Event::PointerMoved(title), button(title, true)]);
    h.run_steps(2);
    let away = title + egui::vec2(300.0, 200.0);
    h.input_mut().events.push(egui::Event::PointerMoved(away));
    h.run_steps(2);
    assert!(h.ctx.dragged_id().is_some(), "the title bar is dragged");
    press(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(h.state().session.view.full_screen);
    h.input_mut().events.push(button(away, false));
    h.run_steps(2);
    assert!(h.state().session.view.full_screen);
    let docked = nodalia_ui::panes::Place::Docked(nodalia_ui::panes::Edge::Start);
    assert_eq!(super::pane_state(h.state(), Pane::Navigation).place, docked, "the drag was cancelled");
}

/// With Navigation docked left, Comments dropped over Navigation's outer third docks left of
/// it, where the preview showed, and the order survives a restart; over Navigation's inner
/// third it goes back inside.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn comments_dropped_over_navigations_outer_third_docks_left_of_it() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.run("view.commentsPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    // A docked pane's title bar starts at its panel's left edge.
    let panel = |h: &egui_kittest::Harness<'static, crate::WordApp>, pane: Pane| h.get_by_label(&format!("Move Pane: {}", pane.title())).rect();
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let drag = |h: &mut egui_kittest::Harness<'static, crate::WordApp>, to: egui::Pos2| {
        let from = h.get_by_label("Move Pane: Comments").rect().center();
        h.input_mut().events.extend([egui::Event::PointerMoved(from), button(from, true)]);
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::PointerMoved(from + egui::vec2(-8.0, 6.0)));
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::PointerMoved(to));
        h.run_steps(1);
        h.input_mut().events.push(button(to, false));
        h.run_steps(3);
    };
    let nav = panel(&h, Pane::Navigation);
    drag(&mut h, egui::pos2(nav.left() + 60.0, nav.center().y));
    let (comments, nav_after) = (panel(&h, Pane::Comments), panel(&h, Pane::Navigation));
    assert_eq!(comments.left(), nav.left(), "Comments is outermost");
    assert!(nav_after.left() > comments.right(), "Navigation sits inside it");
    assert_eq!(super::open(h.state()), vec![Pane::Comments, Pane::Navigation]);

    let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
    let mut next = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
    next.apply_prefs(serde_json::from_slice(&saved).unwrap());
    next.session.view.comments_pane = true;
    assert_eq!(super::open(&next), vec![Pane::Comments, Pane::Navigation], "the order is kept");

    let nav = panel(&h, Pane::Navigation);
    let width = Pane::Navigation.default_state().size.unwrap();
    drag(&mut h, egui::pos2(nav.left() + width * 0.85, nav.center().y));
    assert_eq!(super::open(h.state()), vec![Pane::Navigation, Pane::Comments]);
    assert!(panel(&h, Pane::Comments).left() > panel(&h, Pane::Navigation).right(), "back inside Navigation");

    let mut junk = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
    junk.apply_prefs(serde_json::from_str(r#"{"paneOrder": ["comments", 3, "nope", "comments", "navigation"], "navPane": true}"#).unwrap());
    assert_eq!(junk.ui.pane_order, vec!["comments", "navigation"], "unknown and repeated keys are dropped");
    for bad in [serde_json::json!({"pane": "comments", "before": "comments"}), serde_json::json!({"pane": "comments", "before": 7})] {
        assert!(junk.run("ui.paneDock", bad.clone()).is_err(), "{bad}");
    }
    junk.run("ui.paneDock", serde_json::json!({"pane": "navigation", "before": null})).unwrap();
    assert_eq!(junk.ui.pane_order.last().map(String::as_str), Some("navigation"));
}

/// An F6 the user bound runs its command; plain F6 still moves to the panes when only
/// Shift+F6 is bound.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_user_bound_f6_runs_its_command() {
    for key in ["F6", "Shift+F6"] {
        let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        app.session.keymap = letra_engine::keymap::KeyMap::from_value(&serde_json::json!({"assigned": {key: "view.focus"}}));
        let mut h = pane_harness(app);
        assert!(h.state().canvas.focused);
        let m = if key == "F6" { egui::Modifiers::NONE } else { egui::Modifiers::SHIFT };
        press(&mut h, egui::Key::F6, m);
        assert!(h.state().session.view.focus_mode, "{key} ran its command");
        press(&mut h, egui::Key::F6, m);
        assert!(!h.state().session.view.focus_mode, "{key} ran its command again");
        if key == "Shift+F6" {
            h.state_mut().canvas.want_focus = true;
            h.run_steps(2);
            press(&mut h, egui::Key::F6, egui::Modifiers::NONE);
            assert!(!h.state().canvas.focused, "plain F6 moved the keyboard to the pane");
        }
    }
}

/// Every pane's body fits a pane at the 200 pt minimum width (the host clips what doesn't):
/// button rows wrap and fields narrow. Restrict Editing shows its style list and password
/// fields.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn pane_bodies_fit_the_narrowest_pane() {
    // The narrowest pane less its gaps and margins.
    const BODY: f32 = 180.0;
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("select.all", serde_json::json!({})).unwrap();
    app.run("edit.copy", serde_json::json!({})).unwrap();
    app.restrict =
        crate::dialogs_review::RestrictPane { open: true, formatting: true, show_styles: true, editing: true, asking: true, ..Default::default() };
    let panes = [
        Pane::Navigation,
        Pane::Clipboard,
        Pane::Styles,
        Pane::StyleInspector,
        Pane::Accessibility,
        Pane::Academic,
        Pane::AltText,
        Pane::FormatShape,
        Pane::RestrictEditing,
        Pane::Proofing,
        Pane::Comments,
    ];
    let widths = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = widths.clone();
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
        move |ui, app: &mut crate::WordApp| {
            // Fonts take effect the frame after they are installed.
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            let mut row = Vec::new();
            for pane in panes {
                let width = ui
                    .allocate_ui_with_layout(vec2(BODY, 1200.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_max_width(BODY);
                        Content { app: &mut *app, style: None }.body(ui, &pane);
                        ui.min_rect().width()
                    })
                    .inner;
                row.push((pane, width));
            }
            *seen.borrow_mut() = row;
        },
        app,
    );
    h.run_steps(3);
    let widths = widths.borrow();
    assert_eq!(widths.len(), panes.len());
    let wide: Vec<_> = widths.iter().filter(|(_, width)| *width > BODY + 0.5).collect();
    assert!(wide.is_empty(), "wider than the pane: {wide:?}");
}

/// Nodalia Design draws a pane's cards, fields and buttons as fills: none has an outline.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn pane_controls_are_fills_without_an_outline() {
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("The quick brwn fox.")), crate::Services::default());
    app.run("review.spelling", serde_json::json!({})).unwrap();
    assert!(app.spelling_review.is_some());
    app.run("insert.shape", serde_json::json!({"kind": "rectangle"})).unwrap();
    app.restrict =
        crate::dialogs_review::RestrictPane { open: true, formatting: true, show_styles: true, editing: true, asking: true, ..Default::default() };
    let panes = [Pane::Proofing, Pane::StyleInspector, Pane::RestrictEditing, Pane::FormatShape, Pane::AltText, Pane::Navigation, Pane::Styles];
    let mut frames = 0;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2100.0, 900.0)).build_ui_state(
        move |ui, app: &mut crate::WordApp| {
            frames += 1;
            if frames == 1 {
                crate::theme::install_fonts(ui.ctx());
                return;
            }
            ui.horizontal_top(|ui| {
                for pane in panes {
                    ui.allocate_ui_with_layout(vec2(280.0, 900.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        Content { app: &mut *app, style: None }.body(ui, &pane);
                    });
                }
            });
        },
        app,
    );
    h.run_steps(4);
    fn outlined(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(r) if r.stroke.width > 0.0 && r.stroke.color.a() > 0 && r.rect.width() > 24.0 => out.push(r.rect),
            egui::Shape::Vec(v) => v.iter().for_each(|s| outlined(s, out)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    h.output().shapes.iter().for_each(|s| outlined(&s.shape, &mut found));
    assert!(found.is_empty(), "outlined: {found:?}");
}

/// The Pages tab shows a picture of each page, one more a frame, and a press on one goes to it.
/// Editing a page draws its picture again.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn the_pages_tab_pictures_the_pages_and_goes_to_them() {
    use egui_kittest::kittest::Queryable;
    let text = vec!["A line of the handbook."; 120].join("\n");
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text(&text)), crate::Services::default());
    app.ui.nav_tab = "pages".into();
    let pages = app.session.layout().pages.len();
    assert!(pages >= 3, "{pages}");
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(260.0, 2400.0)).build_ui_state(
        move |ui, app: &mut crate::WordApp| {
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            Content { app, style: None }.body(ui, &Pane::Navigation);
        },
        app,
    );
    let pictures = |h: &egui_kittest::Harness<crate::WordApp>| -> Vec<egui::TextureId> {
        fn textured(shape: &egui::Shape, out: &mut Vec<egui::TextureId>) {
            match shape {
                egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => out.push(m.texture_id),
                egui::Shape::Rect(r) => out.extend(r.brush.as_ref().map(|b| b.fill_texture_id)),
                egui::Shape::Vec(v) => v.iter().for_each(|s| textured(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        h.output().shapes.iter().for_each(|s| textured(&s.shape, &mut out));
        out
    };
    h.run_steps(pages + 3);
    let before = pictures(&h);
    assert_eq!(before.len(), pages, "a picture for each page");
    h.get_by_label("Page 2").click();
    h.run_steps(3);
    let caret = h.state().session.sel.focus.clone();
    assert_eq!(h.state_mut().session.layout().page_of(&caret), Some(1), "the caret is on page 2");
    h.state_mut().run("text.insert", serde_json::json!({"text": "New words "})).unwrap();
    h.run_steps(pages + 3);
    let after = pictures(&h);
    assert_eq!(after.len(), pages);
    assert_ne!(after[1], before[1], "the edited page is drawn again");
    assert_eq!(after[0], before[0], "a page that did not change is kept");
}

/// The Styles pane opens on the style of the text, wherever it is in the list.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn the_styles_pane_scrolls_to_the_current_style() {
    use egui_kittest::kittest::Queryable;
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("para.style", serde_json::json!({"style": "Title"})).unwrap();
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(260.0, 420.0)).build_ui_state(
        move |ui, app: &mut crate::WordApp| {
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            super::styles(app, ui);
        },
        app,
    );
    h.run_steps(30);
    let row = h.get_by_label("Title").rect();
    assert!(row.top() > 180.0 && row.bottom() < 420.0, "Title is out of view: {row:?}");
}

/// Two buttons share a line only while both labels are whole; longer ones are stacked, not cut.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_button_pair_stacks_when_a_label_would_be_cut() {
    use egui_kittest::kittest::Queryable;
    for (labels, stacked) in [(["Clear All", "Styles Pane"], false), (["Borrar todo", "Panel de estilos"], true)] {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 200.0)).build_ui(move |ui| {
            crate::theme::install_fonts(ui.ctx());
            ui.allocate_ui_with_layout(vec2(218.0, 200.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_max_width(218.0);
                let look = crate::backstage::look(ui);
                crate::pane_parts::button_pair(ui, &look, labels);
            });
        });
        h.run_steps(3);
        let [a, b] = labels.map(|label| h.get_by_label(label).rect());
        assert_eq!(a.bottom() <= b.top(), stacked, "{labels:?}: {a:?} {b:?}");
        assert!(b.right() <= 218.0 + 8.5, "{labels:?} leaves the pane: {b:?}");
    }
}

/// #4482: at the 200 pt minimum width every Navigation tab is whole, in the longest labels. The
/// fixture puts the longest translation of each tab in nodalia-i18n (at `nodalia-i18n.rev`) side by
/// side; with the catalogs built in, every interface language is checked too, and none may have
/// a wider tab than the fixture (else the fixture needs the new longest label).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_tabs_fit_the_narrowest_pane_in_every_language() {
    use egui_kittest::kittest::Queryable;
    // The language is thread-local: put English back even when an assertion fails.
    struct English;
    impl Drop for English {
        fn drop(&mut self) {
            crate::i18n::set_current(crate::i18n::Lang::EN);
        }
    }
    let _english = English;
    // The narrowest pane less its gaps and margins.
    const BODY: f32 = 180.0;
    let longest = crate::i18n::fixture_lang("x-fixture", "\tHeadings\tÜberschriften\n\tPages\tСтраницы\n\tResults\tEredmények\n");
    let mut widest = Vec::new();
    let mut langs = vec![longest];
    if crate::i18n::catalogs_embedded() {
        // Chinese, Japanese and Korean need a nodalia-fonts build (their labels are short anyway).
        let cjk = !letra_fonts::ui_cjk_fonts(false).is_empty();
        langs.extend(crate::i18n::Lang::all().filter(|l| cjk || !l.uses_cjk()));
    }
    for (n, lang) in langs.into_iter().enumerate() {
        let app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Hello")), crate::Services::default());
        let body = std::rc::Rc::new(std::cell::Cell::new(egui::Rect::NOTHING));
        let seen = body.clone();
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 600.0)).build_ui_state(
            move |ui, app: &mut crate::WordApp| {
                crate::i18n::set_current(lang);
                // Fonts take effect the frame after they are installed.
                if !fonts {
                    crate::theme::apply(ui.ctx(), crate::theme::Appearance::Light);
                    crate::theme::install_fonts_language(ui.ctx(), lang.prefers_hans(), lang.prefers_korean());
                    fonts = true;
                    return;
                }
                let r = ui.allocate_ui_with_layout(vec2(BODY, 600.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_max_width(BODY);
                    Content { app: &mut *app, style: None }.body(ui, &Pane::Navigation);
                });
                seen.set(egui::Rect::from_min_size(r.response.rect.min, vec2(BODY, 600.0)));
            },
            app,
        );
        h.run_steps(3);
        for (i, tab) in ["Headings", "Pages", "Results"].into_iter().enumerate() {
            let label = crate::i18n::tr(lang, tab);
            let r = h.get_by_label(label).rect();
            assert!(body.get().expand(0.5).contains_rect(r), "{}: {label} at {r:?} is cut off by the {BODY} pt body", lang.code());
            let font = egui::TextStyle::Button.resolve(&h.ctx.global_style());
            let text = h.ctx.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font, egui::Color32::WHITE).size().x);
            // A tab that shrank to fit would have elided or wrapped its label inside a rect that
            // still fits the body.
            assert!(r.width() + 0.5 >= text, "{}: {label} is {:.1} pt wide, narrower than its {text:.1} pt label", lang.code(), r.width());
            if n == 0 {
                widest.push(text);
            } else {
                assert!(
                    text <= widest[i] + 0.5,
                    "{}: {label} is wider than the fixture's {tab} label; put {label:?} in the fixture as the longest {tab}",
                    lang.code()
                );
            }
        }
    }
}

/// A pane other than Styles floated from its menu comes back floating, at the same rect, after
/// a restart; junk in `panePlaces` reads as the defaults (#1756).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_floated_pane_floats_again_after_a_restart() {
    use egui_kittest::kittest::Queryable;
    use nodalia_ui::panes::Place;
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    let bar = h.get_by_label_contains("Move Pane: ").rect();
    let on_row = |r: egui::Rect| r.center().y > bar.top() && r.center().y < bar.bottom();
    h.get_all_by_label("Pane Options").find(|n| on_row(n.rect())).expect("the menu button beside the title bar").click();
    h.run_steps(2);
    h.get_by_label("Float").click();
    h.run_steps(3);
    assert_eq!(super::pane_state(h.state(), Pane::Navigation).place, Place::Floating);
    let rect = h.state().ui.pane_places.get("navigation").and_then(|p| p.float).expect("the float rect is kept");

    let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
    let mut next = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
    next.apply_prefs(serde_json::from_slice(&saved).unwrap());
    let state = super::pane_state(&next, Pane::Navigation);
    assert_eq!((state.place, state.float_rect), (Place::Floating, Some(rect)));
    assert_eq!(super::pane_state(&next, Pane::Clipboard), Pane::Clipboard.default_state(), "other panes keep their defaults");

    let mut junk = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
    junk.apply_prefs(
        serde_json::from_str(
            r#"{"panePlaces": {"navigation": {"dock": "top", "float": [1, "x", 3, 4]}, "clipboard": 7, "nope": {}}, "navPane": true}"#,
        )
        .unwrap(),
    );
    assert_eq!(super::pane_state(&junk, Pane::Navigation), Pane::Navigation.default_state(), "junk reads as the default");
    assert!(junk.session.view.nav_pane, "the rest of the file still loads");
    let mut odd = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), crate::Services::default());
    odd.apply_prefs(serde_json::from_str(r#"{"panePlaces": [1, 2], "navPane": true}"#).unwrap());
    assert!(odd.ui.pane_places.is_empty() && odd.session.view.nav_pane);
}

/// `ui.paneDock` docks or floats any pane and reads its place, as the pane's menu does
/// (#1756); Styles goes through `view.stylesPaneDock`; junk is refused and changes nothing.
#[test]
fn pane_dock_command_docks_floats_and_reads_each_pane() {
    use nodalia_ui::panes::{Edge, Place};
    use serde_json::json;
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation"})).unwrap(), json!({"pane": "navigation", "dock": "left"}));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "comments"})).unwrap(), json!({"pane": "comments", "dock": "right"}));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation", "dock": "float"})).unwrap()["dock"], "float");
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Floating);
    app.run("ui.paneDock", json!({"pane": "comments", "dock": "left"})).unwrap();
    assert_eq!(super::pane_state(&app, Pane::Comments).place, Place::Docked(Edge::Start));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "styles", "dock": "float"})).unwrap(), json!({"pane": "styles", "dock": "float"}));
    assert_eq!(app.session.view.styles_pane_dock, letra_engine::StylesPaneDock::Floating);
    assert!(!app.ui.pane_places.contains_key("styles"), "Styles keeps its place in the view state");
    for junk in [
        json!({}),
        json!({"pane": "nope", "dock": "left"}),
        json!({"pane": 3}),
        json!({"pane": "navigation", "dock": "top"}),
        json!({"pane": "navigation", "dock": 1}),
        json!({"pane": "navigation", "dock": null}),
    ] {
        assert!(app.run("ui.paneDock", junk.clone()).is_err(), "{junk}");
    }
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Floating, "junk changed nothing");
}

/// Explicit `left` / `right` stay on the physical window sides in an Arabic (RTL) interface;
/// defaults still flip to the reading-start side. Covers `ui.paneDock` and `view.stylesPaneDock`.
#[test]
fn pane_dock_left_and_right_are_physical_in_rtl() {
    use nodalia_ui::panes::{Edge, Place};
    use serde_json::json;
    let arabic = crate::i18n::fixture_lang("ar", "\tHome\tالرئيسية\n");
    crate::i18n::set_current(arabic);
    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("")), crate::Services::default());
    // Defaults: Navigation's Start opens on the physical right (reading start) until set.
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Docked(Edge::End));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation"})).unwrap()["dock"], "right");
    // Explicit left stays physical left and is reported as left.
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation", "dock": "left"})).unwrap()["dock"], "left");
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Docked(Edge::Start));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation"})).unwrap()["dock"], "left");
    assert_eq!(app.run("ui.paneDock", json!({"pane": "comments", "dock": "right"})).unwrap()["dock"], "right");
    assert_eq!(super::pane_state(&app, Pane::Comments).place, Place::Docked(Edge::End));
    // Styles through view.stylesPaneDock — same physical contract.
    assert_eq!(app.run("view.stylesPaneDock", json!({"dock": "left"})).unwrap()["dock"], "left");
    assert_eq!(super::pane_state(&app, Pane::Styles).place, Place::Docked(Edge::Start));
    assert_eq!(app.run("view.stylesPaneDock", json!({})).unwrap()["dock"], "left");
    assert_eq!(app.run("view.stylesPaneDock", json!({"dock": "right"})).unwrap()["dock"], "right");
    assert_eq!(super::pane_state(&app, Pane::Styles).place, Place::Docked(Edge::End));
    // A host Place request (Dock Left menu / drag) saves physical left without flipping.
    super::apply(&mut app, nodalia_ui::panes::PaneRequest::Place(Pane::Clipboard, Place::Docked(Edge::Start)));
    assert_eq!(app.ui.pane_places.get("clipboard").and_then(|p| p.dock), Some(super::SavedDock::Left));
    assert_eq!(super::pane_state(&app, Pane::Clipboard).place, Place::Docked(Edge::Start));
    crate::i18n::set_current(crate::i18n::Lang::EN);
}

/// #3032: Delete is greyed out for built-in styles in the Styles pane (the engine refuses
/// them — `crates/engine/src/cmd/para.rs`), while custom styles keep it enabled.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn built_in_styles_grey_out_delete_in_the_styles_pane() {
    use egui_kittest::kittest::{NodeT, Queryable};

    /// Draw only the pane, so each style name labels exactly one node — the ribbon's Styles
    /// gallery shows the same names — right-click the row, and report whether its Delete is
    /// greyed out.
    fn delete_is_disabled(style: &str) -> bool {
        let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Hello")), crate::Services::default());
        app.run("styles.create", serde_json::json!({"name": "Callout"})).unwrap();
        // The pane writes in the "semibold" family, which the app installs with the rest of the
        // interface fonts (`chrome::title_bar`). Fonts take effect the frame after they are set,
        // so the first frame only installs them and the pane is drawn from the second on.
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                if !fonts {
                    crate::theme::install_fonts(ui.ctx());
                    fonts = true;
                    return;
                }
                super::styles(app, ui);
            },
            app,
        );
        h.run_steps(4);
        h.get_by_label(style).click_secondary();
        h.run_steps(3);
        h.get_by_label("Delete").accesskit_node().is_disabled()
    }
    assert!(delete_is_disabled("Normal"), "the built-in style's Delete is greyed out");
    assert!(!delete_is_disabled("Callout"), "the custom style's Delete stays enabled");
}

/// #3382: a long comment's card in the Comments pane stops at ten lines of text, so its buttons
/// and the card after it stay in view.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_long_comment_card_keeps_its_buttons_and_the_next_card_in_view() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(
        letra_engine::Session::new(letra_doc::Document::from_text("Alpha paragraph one.\n\nBeta paragraph two.")),
        crate::Services::default(),
    );
    app.run("select.text", serde_json::json!({"text": "Alpha"})).unwrap();
    let long = (1..=200).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
    app.run("review.newComment", serde_json::json!({"text": long})).unwrap();
    app.run("select.text", serde_json::json!({"text": "Beta"})).unwrap();
    app.run("review.newComment", serde_json::json!({"text": "Short note."})).unwrap();
    app.run("view.commentsPane", serde_json::json!({"value": true})).unwrap();
    let h = pane_harness(app);
    let go_to: Vec<egui::Rect> = h.get_all_by_label("Go to").map(|n| n.rect()).collect();
    assert_eq!(go_to.len(), 2, "one Go to button per card");
    assert!(go_to.iter().all(|r| r.max.y < 900.0), "both cards' buttons are in view: {go_to:?}");
}

/// A comment and the replies to it are one card: it is gone to, answered and resolved once, and
/// each text has its own Delete.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_thread_is_one_card_with_one_set_of_actions() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Alpha Beta")), crate::Services::default());
    app.run("select.text", serde_json::json!({"text": "Alpha"})).unwrap();
    app.run("review.newComment", serde_json::json!({"text": "First"})).unwrap();
    let first = app.run("review.comments", serde_json::json!({})).unwrap()[0]["id"].clone();
    app.run("select.text", serde_json::json!({"text": "Beta"})).unwrap();
    app.run("review.newComment", serde_json::json!({"text": "Second"})).unwrap();
    app.run("review.reply", serde_json::json!({"id": first, "text": "Answer"})).unwrap();
    app.run("view.commentsPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    for (label, n) in [("Go to", 2), ("Reply", 2), ("Resolve", 2), ("Delete", 3)] {
        assert_eq!(h.get_all_by_label(label).count(), n, "{label}");
    }
    let top = |h: &egui_kittest::Harness<'static, crate::WordApp>, text: &str| {
        // Its balloon beside the page has the same text; the pane is the one further right.
        h.get_all_by_value(text).map(|n| n.rect()).max_by(|a, b| a.left().total_cmp(&b.left())).expect("the comment's text")
    };
    let (a, answer, b) = (top(&h, "First"), top(&h, "Answer"), top(&h, "Second"));
    assert!(a.bottom() < answer.top() && answer.bottom() < b.top(), "the reply is under its comment: {a:?} {answer:?} {b:?}");
    assert!(answer.left() > a.left() + 8.0, "and set in from it");
    // Reply opens the field at the end of the same card.
    h.get_all_by_label("Reply").next().unwrap().click();
    h.run_steps(3);
    h.input_mut().events.push(egui::Event::Text("Another".into()));
    h.run_steps(2);
    let reply = h.get_all_by_value("Another").map(|n| n.rect()).next().expect("the reply is being written");
    assert!(answer.bottom() < reply.top() && reply.bottom() < b.top(), "the field ends the card: {reply:?}");
}

/// A clipboard card pastes on a press anywhere in it, not only on its text.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_clipboard_card_pastes_wherever_it_is_pressed() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Hi")), crate::Services::default());
    app.run("select.all", serde_json::json!({})).unwrap();
    app.run("edit.copy", serde_json::json!({})).unwrap();
    app.run("caret.docEnd", serde_json::json!({})).unwrap();
    app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    let card = h.get_by_role_and_label(egui::accesskit::Role::Button, "Hi").rect();
    assert!(card.width() > 200.0, "the card is the pane's width: {card:?}");
    let at = egui::pos2(card.center().x, card.bottom() - 3.0);
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(2);
    assert_eq!(h.state().session.doc.plain_text(letra_doc::StoryRef::Body).matches("Hi").count(), 2);
}

/// #4753: the Styles pane's scroll bar has a column of its own, so with the pointer over it the
/// "a" and "¶" markers at the right of each row stay clear of it; its handle still shows, light
/// or dark.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn the_styles_pane_scroll_bar_leaves_the_style_markers_clear() {
    use egui_kittest::kittest::Queryable;
    for appearance in [crate::theme::Appearance::Light, crate::theme::Appearance::Dark] {
        let app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Hello")), crate::Services::default());
        let size = egui::vec2(240.0, 400.0);
        let right = std::rc::Rc::new(std::cell::Cell::new(0.0));
        let edge = right.clone();
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(size).build_ui_state(
            move |ui, app: &mut crate::WordApp| {
                if !fonts {
                    crate::theme::install_fonts(ui.ctx());
                    crate::theme::apply(ui.ctx(), appearance);
                    fonts = true;
                    return;
                }
                edge.set(ui.max_rect().right());
                super::styles(app, ui);
            },
            app,
        );
        h.run_steps(4);
        // On the bar, along the pane's right edge, where it is at its widest.
        h.hover_at(egui::pos2(right.get() - 3.0, size.y - 60.0));
        h.run_steps(20);
        let markers: Vec<egui::Rect> = h.get_all_by_label("¶").chain(h.get_all_by_label("a")).map(|n| n.rect()).collect();
        assert!(markers.len() > 5, "{appearance:?}: the list shows its markers: {markers:?}");
        // Only a scroll bar is a narrow, tall filled rectangle along the list's right edge.
        let bars: Vec<(egui::Rect, egui::Color32)> = h
            .output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.width() < 20.0 && r.rect.height() > 3.0 * r.rect.width() => {
                    Some((r.rect.intersect(c.clip_rect), r.fill))
                }
                _ => None,
            })
            .collect();
        assert!(bars.iter().any(|(b, _)| b.x_range().contains(right.get() - 3.0)), "{appearance:?}: the pointer is on the bar: {bars:?}");
        let covered: Vec<_> = markers.iter().filter(|m| bars.iter().any(|(b, _)| b.intersects(**m))).collect();
        assert!(covered.is_empty(), "{appearance:?}: the scroll bar {bars:?} covers markers {covered:?}");
        // The track is the pane's field colour; the handle stands out from it.
        let track = h.ctx.global_style().visuals.extreme_bg_color;
        assert!(
            bars.iter().any(|(_, fill)| fill.r().abs_diff(track.r()) > 60),
            "{appearance:?}: the handle shows against the track {track:?}: {bars:?}"
        );
    }
}

/// A docked pane is an island like the ribbon and the page: a whole gap from the window's edge
/// and from the page, on either side, and its title bar has no strip of its own.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn docked_panes_are_islands_apart_from_the_window_and_the_page() {
    use egui_kittest::kittest::Queryable;
    const GAP: f32 = crate::theme::ISLAND_GAP;

    let mut app = crate::WordApp::new(letra_engine::Session::new(letra_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.run("view.academicPane", serde_json::json!({"value": true})).unwrap();
    let h = pane_harness(app);
    let panel = crate::theme::Tokens::get(&h.ctx).panel;
    let island = |label: &str| {
        let title = h.get_by_label(label).rect();
        h.output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill == panel && r.rect.height() > 200.0 && r.rect.contains(title.center()) => {
                    Some((r.rect, r.corner_radius))
                }
                _ => None,
            })
            .next()
            .expect("the pane's island")
    };
    // The harness leaves 8 pt around the window's contents.
    let screen = h.ctx.content_rect().shrink(8.0);
    let (left, corners) = island("Move Pane: Navigation");
    let (right, _) = island("Move Pane: Academic");
    assert_eq!(corners, egui::CornerRadius::same(crate::theme::ISLAND_RADIUS as u8));
    assert!((left.left() - screen.left() - GAP).abs() < 0.6, "{left:?} in {screen:?}");
    assert!((screen.right() - right.right() - GAP).abs() < 0.6, "{right:?} in {screen:?}");
    let page = crate::theme::Tokens::get(&h.ctx).canvas;
    let page = h.output().shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Rect(r) if r.fill == page && r.rect.height() > 200.0 => Some(r.rect),
        _ => None,
    });
    let page = page.expect("the page's island");
    assert!((page.left() - left.right() - GAP).abs() < 0.6, "{left:?} beside {page:?}");
    assert!((right.left() - page.right() - GAP).abs() < 0.6, "{page:?} beside {right:?}");
}
