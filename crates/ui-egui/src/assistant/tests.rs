use letra_engine::Session;

use super::*;
use crate::Services;

fn app() -> WordApp {
    WordApp::new(Session::new(letra_doc::Document::new()), Services::default())
}

fn host(app: &mut WordApp) -> LetraHost<'_> {
    LetraHost { app, lang: Lang::English }
}

fn text_of(app: &mut WordApp) -> String {
    app.execute("document.text", json!({})).ok().and_then(|v| v.get("text").and_then(Value::as_str).map(str::to_string)).unwrap_or_default()
}

/// The tools the model is offered: every one named once, each schema an object, and only the
/// ones that leave the document alone run without being asked about.
#[test]
fn the_tools_are_named_once_and_only_readers_run_unasked() {
    let mut a = app();
    let tools = host(&mut a).tools();
    let mut names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "a tool is listed twice");
    for t in &tools {
        assert_eq!(t.schema["type"], "object", "{}", t.name);
        assert!(!t.description.is_empty(), "{}", t.name);
    }
    for edit in ["type_text", "insert_table", "run_command", "set_document_text", "build_document", "set_design", "style_blocks", "run_commands"] {
        assert!(tools.iter().any(|t| t.name == edit && !t.read_only), "{edit} must wait for the person");
    }
    for read in ["read_blocks", "get_selection", "get_paragraph", "list_commands", "select_text", "review_document"] {
        assert!(tools.iter().any(|t| t.name == read && t.read_only), "{read} is a reader");
    }
}

/// The assistant edits through the commands and a turn undoes in the number of steps it made.
#[test]
fn typing_and_selecting_change_the_document_and_undo_takes_them_back() {
    let mut a = app();
    let mut h = host(&mut a);
    let start = h.undo_depth();
    h.call("type_text", &json!({"text": "Hello world"})).unwrap();
    h.call("select_text", &json!({"text": "world"})).unwrap();
    h.call("type_text", &json!({"text": "Letra"})).unwrap();
    assert!(h.undo_depth() > start);
    let depth = h.undo_depth() - start;
    assert_eq!(text_of(&mut a), "Hello Letra");
    host(&mut a).undo(depth).unwrap();
    assert_eq!(text_of(&mut a), "");
}

/// Typing the person did just before is not swallowed into the assistant's step: undoing the
/// turn leaves it.
#[test]
fn an_edit_never_joins_the_typing_before_it() {
    let mut a = app();
    a.execute("text.insert", json!({"text": "mine "})).unwrap();
    let mut h = host(&mut a);
    let start = h.undo_depth();
    h.call("type_text", &json!({"text": "theirs"})).unwrap();
    let steps = h.undo_depth() - start;
    assert!(steps >= 1);
    h.undo(steps).unwrap();
    assert_eq!(text_of(&mut a), "mine ");
}

#[test]
fn paragraphs_split_into_blocks_and_the_snapshot_lists_them() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("type_text", &json!({"text": "One\nTwo\nThree", "paragraphs": true})).unwrap();
    let snap = h.context().unwrap();
    let blocks = snap["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 3, "{snap}");
    assert_eq!(blocks[1]["text"], "Two");
    assert_eq!(snap["blockCount"], 3);
    let read = h.call("read_blocks", &json!({"from": 1, "count": 1})).unwrap();
    assert_eq!(read["total"], 3);
    assert_eq!(read["blocks"][0]["text"], "Two");
}

#[test]
fn a_table_is_inserted_filled() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("insert_table", &json!({"values": [["Name", "Qty"], ["Pens", 3]], "header": true})).unwrap();
    let read = h.call("read_blocks", &json!({})).unwrap();
    let table = read["blocks"].as_array().unwrap().iter().find(|b| b["type"] == "table").expect("a table block");
    assert_eq!(table["rows"], 2);
    assert_eq!(table["cells"][1][0], "Pens");
}

/// A long document's snapshot is shortened and says how to read the rest, so the request stays
/// small; nothing in it grows without bound.
#[test]
fn a_long_document_is_shortened_in_the_snapshot_and_says_so() {
    let block = |i: usize| json!({"index": i, "type": "paragraph", "style": "Normal", "text": "x".repeat(900)});
    let inspected = json!({"blocks": (0..300).map(block).collect::<Vec<_>>(), "selection": {"text": ""}});
    let snap = snapshot(&inspected);
    let size = serde_json::to_string(&snap).unwrap().chars().count();
    assert!(size < SNAPSHOT_BUDGET + 2_000, "{size}");
    assert_eq!(snap["blockCount"], 300);
    assert!(snap["note"].as_str().unwrap().contains("read_blocks"));
    let first = snap["blocks"][0]["text"].as_str().unwrap();
    assert!(first.chars().count() <= LONG_BLOCK + 1);
}

#[test]
fn a_short_document_is_not_shortened() {
    let inspected = json!({"blocks": [{"index": 0, "type": "paragraph", "style": "Normal", "text": "Hello", "runs": [1, 2, 3]}]});
    let snap = snapshot(&inspected);
    assert_eq!(snap["blocks"][0]["text"], "Hello");
    assert!(snap["blocks"][0].get("runs").is_none(), "run-by-run formatting stays out of the snapshot");
    assert!(snap.get("note").is_none());
}

/// Files, windows and printing are the person's: a command in those families is refused with a
/// reason the model can act on, and the document is untouched.
#[test]
fn file_and_window_commands_are_refused() {
    let mut a = app();
    let mut h = host(&mut a);
    for c in ["file.save", "file.close", "file.open", "ui.screenshot", "view.switchWindows", "printing.print"] {
        let e = h.call("run_command", &json!({"command": c})).unwrap_err();
        assert!(e.contains("not available"), "{c}: {e}");
    }
    assert!(!forbidden("format.bold") && !forbidden("insert.table"));
}

#[test]
fn commands_are_found_by_what_they_do_and_never_include_the_forbidden() {
    let mut a = app();
    let mut h = host(&mut a);
    let found = h.call("list_commands", &json!({"query": "bold"})).unwrap();
    let ids: Vec<_> = found["commands"].as_array().unwrap().iter().filter_map(|c| c["id"].as_str()).collect();
    assert!(ids.contains(&"format.bold"), "{ids:?}");
    let all = h.call("list_commands", &json!({})).unwrap();
    assert!(all["commands"].as_array().unwrap().len() <= MAX_COMMANDS);
    for c in all["commands"].as_array().unwrap() {
        assert!(!forbidden(c["id"].as_str().unwrap_or("")), "{c}");
    }
}

#[test]
fn a_command_runs_on_the_selection() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("type_text", &json!({"text": "Make this bold"})).unwrap();
    h.call("select_text", &json!({"text": "bold"})).unwrap();
    h.call("run_command", &json!({"command": "format.bold"})).unwrap();
    let sel = h.call("get_selection", &json!({})).unwrap();
    assert_eq!(sel["text"], "bold");
    assert_eq!(sel["format"]["bold"], true, "{sel}");
}

#[test]
fn bad_input_is_an_error_the_model_can_read_never_a_panic() {
    let mut a = app();
    let mut h = host(&mut a);
    assert!(h.call("type_text", &json!({})).unwrap_err().contains("`text`"));
    assert!(h.call("insert_table", &json!({})).unwrap_err().contains("`values`"));
    assert!(h.call("get_paragraph", &json!({"index": "x"})).unwrap_err().contains("`index`"));
    assert!(h.call("get_paragraph", &json!({"index": 99_999})).is_err());
    assert!(h.call("select_text", &json!({"text": "nowhere at all"})).is_err());
    assert!(h.call("run_command", &json!({"command": "no.such.command"})).is_err());
    assert!(h.call("nope", &json!({})).unwrap_err().contains("no tool"));
    assert!(h.call("read_blocks", &json!({"from": 10_000_000, "count": 99_999_999})).is_ok());
}

#[test]
fn the_approval_card_says_what_will_happen_in_both_languages() {
    let mut a = app();
    let en = LetraHost { app: &mut a, lang: Lang::English };
    assert_eq!(en.describe("type_text", &json!({"text": "Hi"})).unwrap(), "Type “Hi”");
    assert_eq!(en.describe("insert_table", &json!({"values": [[1, 2], [3, 4], [5, 6]]})).unwrap(), "Insert a table of 3 × 2");
    let run = en.describe("run_command", &json!({"command": "format.bold"})).unwrap();
    assert!(run.starts_with("Run ") && run.contains("format.bold"), "{run}");
    let long = en.describe("type_text", &json!({"text": "y".repeat(500)})).unwrap();
    assert!(long.chars().count() < 120, "{long}");
    assert!(en.describe("get_selection", &json!({})).is_none());
    let es = LetraHost { app: &mut a, lang: Lang::Spanish };
    assert_eq!(es.describe("type_text", &json!({"text": "Hola"})).unwrap(), "Escribir «Hola»");
    assert!(es.suggestions(Lang::Spanish)[0].starts_with("Resume"));
    assert!(es.suggestions(Lang::English)[0].starts_with("Summarise"));
}

/// The button, the panel and the Preferences section draw in a real frame, and the panel takes
/// the right edge only while the chat is open.
#[test]
fn the_button_and_the_panel_draw_in_a_frame() {
    let ctx = egui::Context::default();
    let mut a = app();
    let frame = |a: &mut WordApp| {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            a.logic(ui.ctx());
            a.ui(ui);
        })
        .drop_without_applying_deltas();
    };
    for _ in 0..4 {
        frame(&mut a);
    }
    assert!(a.assistant.is_some(), "the title bar made the assistant");
    let a_open = |a: &mut WordApp, open: bool| {
        if let Some(x) = a.assistant.as_mut() {
            x.open = open;
        }
    };
    a_open(&mut a, true);
    frame(&mut a);
    frame(&mut a);
    a_open(&mut a, false);
    frame(&mut a);
}

/// Enter in the chat box sends the message; Shift+Enter breaks the line instead.
#[test]
fn enter_sends_and_shift_enter_breaks_the_line() {
    use egui_kittest::kittest::Queryable;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app(),
    );
    h.run_steps(6);
    h.state_mut().run("ui.assistant", json!({"open": true})).unwrap();
    h.run_steps(4);
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
    h.run_steps(2);
    h.event(egui::Event::Text("hola".into()));
    h.run_steps(2);
    assert_eq!(h.state().assistant.as_ref().map(|a| a.draft.clone()).as_deref(), Some("hola"));
    let key = |h: &mut egui_kittest::Harness<WordApp>, shift: bool| {
        let modifiers = if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
        h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: Some(egui::Key::Enter), pressed: true, repeat: false, modifiers });
        h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: Some(egui::Key::Enter), pressed: false, repeat: false, modifiers });
        h.run_steps(3);
    };
    key(&mut h, true);
    let draft = h.state().assistant.as_ref().map(|a| a.draft.clone()).unwrap_or_default();
    assert_eq!(draft, "hola\n", "Shift+Enter breaks the line and sends nothing");
    key(&mut h, false);
    let a = h.state().assistant.as_ref().unwrap();
    assert!(a.draft.is_empty(), "Enter sends: the draft is left {:?}", a.draft);
}

/// The chat is open for the document it was opened in; another document starts with it closed
/// and the first one still has it open when it comes back.
#[test]
fn the_chat_is_open_per_document() {
    let mut a = app();
    let ctx = egui::Context::default();
    a.ctx = Some(ctx);
    let first = a.session.document_id();
    a.run("ui.assistant", json!({"open": true})).unwrap();
    assert!(a.assistant_open_docs.contains(&first));
    a.run("file.new", json!({})).unwrap();
    a.sync_document();
    assert_ne!(a.shown_document, first, "another document is in front");
    a.assistant_show_for_document();
    assert!(!a.assistant.as_ref().unwrap().open, "the new document starts with the chat closed");
    a.run("ui.assistant", json!({"open": true})).unwrap();
    a.run("ui.assistant", json!({"open": false})).unwrap();
    assert!(a.assistant_open_docs.contains(&first), "closing it here leaves the first document's chat open");
}

fn blocks_of(a: &mut WordApp) -> Vec<Value> {
    let r = a.execute("document.inspect", json!({})).unwrap();
    r["blocks"].as_array().cloned().unwrap_or_default()
}

fn proposal() -> Value {
    json!({
        "design": {"theme": "Studio", "styleSet": "lines", "spacing": "open", "bodySize": 11.5},
        "pageNumbers": true,
        "footer": "Proposal",
        "blocks": [
            {"type": "title", "text": "Website redesign"},
            {"type": "subtitle", "text": "A proposal for Acme"},
            {"type": "heading", "level": 1, "text": "Summary"},
            {"type": "paragraph", "text": "We will rebuild the site in **six weeks**, with a *clear* path to launch."},
            {"type": "callout", "title": "Outcome", "text": "Faster pages and a simpler checkout."},
            {"type": "heading", "level": 1, "text": "Scope"},
            {"type": "bullets", "items": ["Research", "Design", "Build"]},
            {"type": "numbered", "items": ["Kick-off", "Review", "Launch"]},
            {"type": "heading", "level": 1, "text": "Budget"},
            {"type": "table", "values": [["Phase", "Weeks", "Cost"], ["Research", 1, "4,000"], ["Design", 2, "9,500"], ["Total", 6, "31,500"]], "totalRow": true},
            {"type": "quote", "text": "Design is how it works.", "by": "A client"},
        ]
    })
}

/// A whole document in one call comes out with real styles, a list, a styled table and passes
/// the design check.
#[test]
fn build_document_writes_a_finished_document() {
    let mut a = app();
    let mut h = host(&mut a);
    let r = h.call("build_document", &proposal()).unwrap();
    assert!(r["blocks"].as_u64().unwrap() >= 10, "{r}");
    let blocks = blocks_of(&mut a);
    let styles: Vec<&str> = blocks.iter().filter_map(|b| b["style"].as_str()).collect();
    for want in ["Title", "Subtitle", "Heading1", "ListParagraph", "Quote"] {
        assert!(styles.contains(&want), "{want} in {styles:?}");
    }
    let table = blocks.iter().find(|b| b["type"] == "table").expect("a table");
    assert_eq!(table["cells"][3][0], "Total");
    let review = host(&mut a).call("review_document", &json!({})).unwrap();
    assert_eq!(review["clean"], json!(true), "{review}");
}

/// The emphasis markers become formatting, not stray asterisks.
#[test]
fn emphasis_markers_become_bold_and_italic() {
    let mut a = app();
    host(&mut a).call("build_document", &json!({"blocks": [{"type": "paragraph", "text": "A **bold** and *slanted* word"}]})).unwrap();
    let text = text_of(&mut a);
    assert_eq!(text.trim(), "A bold and slanted word");
    let p = a.execute("document.paragraph", json!({"path": [0]})).unwrap();
    let runs = p["paragraph"]["runs"].to_string();
    assert!(runs.contains("\"bold\":true") && runs.contains("\"italic\":true"), "{runs}");
}

/// A tool call is one undo step, whatever it did inside.
#[test]
fn a_build_is_one_undo_step() {
    let mut a = app();
    let mut h = host(&mut a);
    let start = h.undo_depth();
    h.call("build_document", &proposal()).unwrap();
    assert_eq!(h.undo_depth() - start, 1);
    h.undo(1).unwrap();
    assert_eq!(text_of(&mut a), "");
}

/// A call that fails halfway leaves the document as it was.
#[test]
fn a_failed_build_changes_nothing() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("type_text", &json!({"text": "Mine"})).unwrap();
    // The person's own redo history is not the assistant's to lose.
    h.call("type_text", &json!({"text": " more"})).unwrap();
    h.undo(1).unwrap();
    let redo_before = a.session.redo_label().map(str::to_string);
    let mut h = host(&mut a);
    let depth = h.undo_depth();
    let before = text_of(&mut a);
    let bad = json!({"blocks": [{"type": "heading", "text": "Fine"}, {"type": "table", "values": []}]});
    let e = host(&mut a).call("build_document", &bad).unwrap_err();
    assert!(e.contains("block 1"), "{e}");
    assert_eq!(text_of(&mut a), before);
    assert_eq!(host(&mut a).undo_depth(), depth);
    assert_eq!(a.session.redo_label().map(str::to_string), redo_before, "and the redo history is as it was");
    assert!(a.session.can_redo());
    let e = host(&mut a).call("build_document", &json!({"blocks": [{"type": "nonsense"}]})).unwrap_err();
    assert!(e.contains("unknown block type"), "{e}");
}

#[test]
fn style_blocks_restyles_what_exists() {
    let mut a = app();
    host(&mut a).call("type_text", &json!({"text": "Heading text\nBody text", "paragraphs": true})).unwrap();
    let r = host(&mut a).call("style_blocks", &json!({"from": 0, "style": "Heading1", "align": "center"})).unwrap();
    assert_eq!(r["styled"], 1);
    let blocks = blocks_of(&mut a);
    assert_eq!(blocks[0]["style"], "Heading1");
    assert_eq!(blocks[1]["style"], "Normal");
    let e = host(&mut a).call("style_blocks", &json!({"from": 9})).unwrap_err();
    assert!(e.contains("no block 9"), "{e}");
}

/// Asking for a list on paragraphs that already are one keeps it (the command alone toggles).
#[test]
fn style_blocks_list_keeps_an_existing_list() {
    let mut a = app();
    host(&mut a).call("type_text", &json!({"text": "One\nTwo\nThree", "paragraphs": true})).unwrap();
    host(&mut a).call("style_blocks", &json!({"from": 0, "to": 1, "list": "bullets"})).unwrap();
    host(&mut a).call("style_blocks", &json!({"from": 0, "to": 2, "list": "bullets"})).unwrap();
    let blocks = blocks_of(&mut a);
    assert!(blocks.iter().take(3).all(|b| b.get("list").is_some()), "{blocks:?}");
    host(&mut a).call("style_blocks", &json!({"from": 0, "to": 2, "list": "none"})).unwrap();
    assert!(blocks_of(&mut a).iter().take(3).all(|b| b.get("list").is_none()));
}

#[test]
fn run_commands_is_a_batch_that_is_all_or_nothing() {
    let mut a = app();
    let mut h = host(&mut a);
    let start = h.undo_depth();
    let ok = json!({"commands": [{"command": "text.insert", "params": {"text": "x"}}, {"command": "format.bold"}]});
    h.call("run_commands", &ok).unwrap();
    assert_eq!(h.undo_depth() - start, 1);
    let bad = json!({"commands": [{"command": "text.insert", "params": {"text": "y"}}, {"command": "file.save"}]});
    let e = h.call("run_commands", &bad).unwrap_err();
    assert!(e.contains("not available"), "{e}");
    assert_eq!(text_of(&mut a), "x");
}

/// After edits the host hands the model what is wrong with the look, and says nothing when the
/// document reads as finished.
#[test]
fn the_automatic_check_names_what_looks_unfinished() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("type_text", &json!({"text": "Intro\n\n\n\nSecond", "paragraphs": true})).unwrap();
    let message = host(&mut a).review().expect("a message");
    assert!(message.contains("empty paragraphs"), "{message}");
    let mut clean = app();
    host(&mut clean).call("build_document", &proposal()).unwrap();
    assert!(host(&mut clean).review().is_none());
}

#[test]
fn set_design_changes_the_styles() {
    let mut a = app();
    let r = host(&mut a).call("set_design", &json!({"theme": "Studio", "accent": "8C2F39", "bodySize": 12})).unwrap();
    assert!(r["applied"].as_array().unwrap().len() >= 3, "{r}");
    let e = host(&mut a).call("set_design", &json!({"theme": "Nope"})).unwrap_err();
    assert!(e.contains("design.theme"), "{e}");
}

/// Writes a showcase document and its pages from tool calls alone; run with
/// `LETRA_SHOWCASE_DIR=/some/dir cargo test -p letra-ui-egui showcase -- --ignored`.
#[test]
#[ignore = "writes files; needs LETRA_SHOWCASE_DIR"]
fn showcase_document_is_built_from_tool_calls() {
    let Ok(dir) = std::env::var("LETRA_SHOWCASE_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = app();
    let report = json!({
        "design": {"theme": "Craft", "styleSet": "lines", "spacing": "open", "bodySize": 11, "lineSpacing": 1.3},
        "page": {"margins": "moderate"},
        "header": "Helio Energy · Annual review",
        "pageNumbers": true,
        "blocks": [
            {"type": "cover", "title": "Annual review 2026", "subtitle": "Helio Energy: solar installations in Spain", "author": "Management team"},
            {"type": "toc", "title": "Contents", "levels": 2},
            {"type": "pageBreak"},
            {"type": "heading", "level": 1, "text": "Summary"},
            {"type": "paragraph", "size": 13, "text": "**2026 was the year Helio crossed 10,000 installations.** Revenue grew 38 % while the cost of an installation fell 11 %, and customer satisfaction reached its highest level."},
            {"type": "callout", "title": "Headline", "text": "Revenue of 48.2 M€, up 38 % on 2025, with a margin of 14.6 %."},
            {"type": "heading", "level": 1, "text": "Results"},
            {"type": "heading", "level": 2, "text": "Revenue by region"},
            {"type": "table", "values": [["Region", "Installations", "Revenue (M€)", "Growth"], ["Andalucía", "3,420", "16.4", "+41 %"], ["Cataluña", "2,150", "10.8", "+33 %"], ["Madrid", "1,980", "9.7", "+36 %"], ["Valencia", "1,760", "8.2", "+44 %"], ["Resto", "880", "3.1", "+22 %"], ["Total", "10,190", "48.2", "+38 %"]], "totalRow": true},
            {"type": "caption", "text": "Table 1. Installations and revenue by region, 2026."},
            {"type": "heading", "level": 2, "text": "What drove the year"},
            {"type": "bullets", "items": ["**Residential demand:** the new subsidy cut the payback to 5.5 years.", "**Industrial rooftops:** 14 projects above 500 kW.", "**Installation time:** from 3.1 to 2.2 days per site."]},
            {"type": "quote", "text": "We did not sell panels; we sold bills that get smaller every month.", "by": "Head of Sales"},
            {"type": "heading", "level": 1, "text": "Plan for 2027"},
            {"type": "numbered", "items": ["Open two regional hubs, in Aragón and Galicia.", "Launch the maintenance subscription for existing customers.", "Cut installation time below two days."]},
            {"type": "paragraph", "text": "The plan needs an investment of **6.5 M€**, financed from operating cash flow."},
        ]
    });
    host(&mut a).call("build_document", &report).unwrap();
    let review = host(&mut a).call("review_document", &json!({})).unwrap();
    std::fs::write(dir.join("review.json"), serde_json::to_string_pretty(&review).unwrap()).unwrap();
    a.execute("file.saveAs", json!({"path": dir.join("annual-review.docx").to_string_lossy()})).unwrap();
}
