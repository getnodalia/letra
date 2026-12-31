//! File tab (Backstage): Home/New, Open, Info, Save As, Print, Export, Close, Preferences, About.

use egui::{Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use serde_json::json;

use nodalia_theme::{office, office_file as file, office_home};

use crate::theme::{self, Gap, Tokens, island, medium, regular, semibold};
use crate::{WordApp, icons};

/// The side menu: page id, label and suite icon, the same ones as Celdas and Lámina (#1714).
const PAGES: [(&str, &str, &str); 10] = [
    ("home", "Home", "home"),
    ("new", "New", "new"),
    ("open", "Open", "open"),
    ("info", "Info", "info"),
    ("recover", "Recover", "history"),
    ("save", "Save", "save"),
    ("saveAs", "Save As", "save-as"),
    ("print", "Print", "print"),
    ("export", "Export", "export"),
    ("close", "Close", "close-file"),
];

/// The Backstage pages' keytips, as Word's (#4960): Alt, F, then a letter. V is Word's older
/// Print Preview key, which opens the Print page too.
const KEYTIPS: [(&str, &str); 11] = [
    ("home", "H"),
    ("new", "N"),
    ("open", "O"),
    ("info", "I"),
    ("save", "S"),
    ("saveAs", "A"),
    ("print", "P"),
    ("print", "V"),
    ("export", "E"),
    ("close", "C"),
    ("options", "T"),
];

/// The page a Backstage keytip letter opens.
pub(crate) fn keytip_page(letter: &str) -> Option<&'static str> {
    KEYTIPS.iter().find(|(_, l)| *l == letter).map(|(page, _)| *page)
}

/// The badge a Backstage page shows while its keytips do (the first letter listed).
fn keytip_letter(page: &str) -> Option<&'static str> {
    KEYTIPS.iter().find(|(p, _)| *p == page).map(|(_, l)| *l)
}

/// The menu's bottom group: Preferences and About, held at the foot of the island as in every
/// Nodalia office app.
const BOTTOM: [(&str, &str, &str); 2] = [("options", "Preferences", "settings"), ("about", "About", "help")];

/// Where the menu draws a separator: after Open (making a document) and before the pages that
/// act on the open one.
const SEPARATOR_AFTER: &str = "open";

/// Draws the Backstage side menu and the active page, as two islands under the title bar (the
/// File view the Nodalia office apps share, `nodalia_theme::office`). Without a document only the
/// Home, New, Open and Preferences pages work, and it handles Back, Escape, Save, Save As and
/// Close routing.
pub fn show(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    // No document open (#1129): only the pages that open or create one, and Preferences.
    let has_document = app.has_document();
    if !has_document && !works_without_document(&app.ui.backstage_page) {
        app.ui.backstage_page = "home".into();
    }
    let rtl = crate::rtl::on();
    let edge = if rtl { Gap::Right } else { Gap::Left };
    let (nav_frame, _) = island(&t, egui::Margin { left: 8, right: 8, top: 10, bottom: 10 }, &[edge, Gap::Bottom]);
    crate::rtl::start_panel("backstage_nav")
        .exact_size(office::NAV_WIDTH + 16.0 + theme::ISLAND_GAP)
        // Fixed width: without this egui shows a resize handle that does nothing (#502).
        .resizable(false)
        .show_separator_line(false)
        .frame(nav_frame)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let back = nav_row(ui, if rtl { "arrow-right" } else { "arrow-left" }, tl!("Back"), Row { selected: false, enabled: true, keytip: None });
            // Escape in the built-in file browser closes only the browser.
            if back.clicked() || (!app.file_dialog_open() && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                app.ui.backstage = false;
                app.canvas.want_focus = true;
            }
            ui.add_space(10.0);
            // A window too short for the whole menu scrolls it below the back button (#6639). When the
            // menu fits, Preferences and About stay at its bottom.
            let rows_h = office::NAV_ROW * BOTTOM.len() as f32;
            let fits = ui.available_height();
            egui::ScrollArea::vertical().id_salt("backstage_nav_scroll").auto_shrink([false, false]).show(ui, |ui| {
                let top = ui.cursor().top();
                for (id, label, icon) in PAGES {
                    page_row(app, ui, has_document, id, label, icon);
                    if id == SEPARATOR_AFTER {
                        separator(ui, &t);
                    }
                }
                let gap = top + fits - ui.cursor().top() - rows_h;
                if gap > 0.0 {
                    ui.add_space(gap);
                }
                ui.allocate_ui_with_layout(vec2(office::NAV_WIDTH, rows_h), egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    for (id, label, icon) in BOTTOM.into_iter().rev() {
                        if id == "about" {
                            let row = nav_row(ui, icon, tl!(label), Row { selected: false, enabled: true, keytip: None });
                            if row.clicked() {
                                app.dialog = crate::dialogs::Dialog::open("about", app);
                            }
                        } else {
                            page_row(app, ui, has_document, id, label, icon);
                        }
                    }
                });
            });
        });
    // The menu keeps no gap on its inner side, so the page keeps one on both.
    let (page_frame, _) = island(&t, egui::Margin::ZERO, &[Gap::Left, Gap::Right, Gap::Bottom]);
    egui::CentralPanel::default().frame(page_frame).show(ui, |ui| {
        // The padding sits inside the pages, so the scroll area reaches the island's edge.
        let pad = egui::Frame::NONE.inner_margin(egui::Margin { left: 44, right: 32, top: 26, bottom: 32 });
        // The Print page fills the pane and scrolls its settings and its preview itself (#1156).
        if app.ui.backstage_page == "print" {
            pad.show(ui, |ui| crate::rtl::root(ui, |ui| export_page(app, ui)));
            return;
        }
        // Full width, so the bar sits at the island's edge and the wheel works over the whole page (#5282).
        // No fade at the edges: it is a rectangle and would paint over the island's round corners.
        ui.spacing_mut().scroll.fade.strength = 0.0;
        egui::ScrollArea::vertical().id_salt("backstage_page").auto_shrink([false, true]).show(ui, |ui| {
            pad.show(ui, |ui| {
                // Home has a table and uses the whole island; the other pages are a column.
                if app.ui.backstage_page != "home" {
                    ui.set_max_width(ui.available_width().min(office::CONTENT_WIDTH));
                }
                crate::rtl::root(ui, |ui| match app.ui.backstage_page.as_str() {
                    "home" => home_page(app, ui),
                    "new" => new_page(app, ui),
                    "open" => open_page(app, ui),
                    "saveAs" => save_as_page(app, ui),
                    "info" => info_page(app, ui),
                    "recover" => recovery_page(app, ui),
                    "print" | "export" => export_page(app, ui),
                    "options" => crate::options::page(app, ui),
                    _ => home_page(app, ui),
                })
            })
        });
    });
}

/// How a menu row is drawn.
#[derive(Clone, Copy)]
struct Row {
    selected: bool,
    enabled: bool,
    keytip: Option<&'static str>,
}

/// One page's row: greyed out without a document unless the page works without one (#1129).
fn page_row(app: &mut WordApp, ui: &mut Ui, has_document: bool, id: &'static str, label: &str, icon: &str) {
    let enabled = has_document || works_without_document(id);
    let keytip = if enabled && app.ui.keytips == crate::keytips::Phase::Backstage { keytip_letter(id) } else { None };
    let row = Row { selected: app.ui.backstage_page == id, enabled, keytip };
    if nav_row(ui, icon, tl!(label), row).clicked() {
        go_to_page(app, id);
    }
}

/// A menu row in the Nodalia office style: the selected page in the accent's soft tint with
/// accent ink, a soft fill under the pointer, the icon and label from the leading edge.
fn nav_row(ui: &mut Ui, icon: &str, label: &str, row: Row) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let rtl = crate::rtl::on();
    // An unavailable row is not faded with the page (that washes the icon out): it keeps the
    // icon's shape and weight in the disabled ink, and takes no hover or click.
    let (r, resp) = ui.allocate_exact_size(vec2(office::NAV_WIDTH, office::NAV_ROW), if row.enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, row.enabled, row.selected, label));
    // A row reached with Tab scrolls into view (#6639).
    if resp.gained_focus() {
        resp.scroll_to_me(None);
    }
    let ink = if !row.enabled {
        t.text_disabled
    } else if row.selected {
        ui.painter().rect_filled(r, ROW_RADIUS, t.checked);
        t.accent_text
    } else {
        if resp.hovered() {
            ui.painter().rect_filled(r, ROW_RADIUS, t.hover);
        }
        t.text
    };
    let glyph = Rect::from_center_size(pos2(crate::rtl::lead_x(rtl, r, 22.0), r.center().y), vec2(18.0, 18.0));
    office::nav_icon(ui.painter(), &look(ui), glyph, icon, ink, row.enabled);
    let font = if row.selected { semibold(14.0) } else { regular(14.0) };
    ui.painter().text(pos2(crate::rtl::lead_x(rtl, r, 42.0), r.center().y), crate::rtl::lead_center(rtl), label, font, ink);
    if let Some(letter) = row.keytip {
        crate::keytips::badge(ui, Rect::from_min_size(pos2(r.min.x + 8.0, r.min.y), vec2(20.0, 16.0)), letter);
    }
    resp
}

/// A thin rule between groups of menu rows.
fn separator(ui: &mut Ui, t: &Tokens) {
    let (r, _) = ui.allocate_exact_size(vec2(office::NAV_WIDTH, 17.0), Sense::hover());
    let y = r.center().y;
    ui.painter().line_segment([pos2(r.left() + 12.0, y), pos2(r.right() - 12.0, y)], Stroke::new(1.0, t.border));
}

/// The look the office suite's shared File pieces draw with: Letra's palette and semibold face.
pub(crate) fn look(ui: &Ui) -> office::Look {
    // Built here, not through the assistant's helper: that module is not part of the web build.
    let mode = if ui.visuals().dark_mode { nodalia_theme::Mode::Dark } else { nodalia_theme::Mode::Light };
    office::Look::new(crate::theme::palette(mode)).with_bold(crate::theme::semibold(1.0).family)
}

/// The page's main command (Browse…): filled with the accent, no outline.
pub(crate) fn primary(ui: &mut Ui, icon: &str, label: &str) -> egui::Response {
    let look = look(ui);
    file::button(ui, &look, icon, label, file::ButtonKind::Primary, true)
}

/// A secondary command beside or under the main one.
pub(crate) fn quiet(ui: &mut Ui, icon: &str, label: &str) -> egui::Response {
    let look = look(ui);
    file::button(ui, &look, icon, label, file::ButtonKind::Quiet, true)
}

/// The open document at the top of a page: its name and where it is saved.
fn summary(app: &WordApp, ui: &mut Ui) {
    if !app.has_document() {
        return;
    }
    let name = app.title_stem();
    // A path reads left to right whatever its folders are called.
    let place = match &app.session.path {
        Some(path) => crate::i18n::isolate_path(&path.to_string_lossy()),
        None => tl!("Not saved yet").to_string(),
    };
    let look = look(ui);
    file::summary(ui, &look, "file-text", &name, &place);
}

/// A menu row's corner radius (as `nodalia_theme::office`).
const ROW_RADIUS: f32 = 10.0;

/// Recovery is a separate copy. Leaving this page never discards it.
fn recovery_page(app: &mut WordApp, ui: &mut Ui) {
    heading(ui, "Recover documents");
    ui.label(tl!("Restore opens an unsaved copy. Your original file stays unchanged."));
    ui.add_space(20.0);
    if app.session.password.is_some() {
        ui.label(tl!("Recovery is disabled while this document has a password."));
    }
    if let Some(error) = app.session.recovery_error() {
        ui.label(error);
    }
    if !app.session.recovery_ready() {
        ui.label(tl!("Local recovery is unavailable or still loading."));
    }
    let documents = app.session.recovery_documents();
    if documents.is_empty() && app.session.recovery_ready() {
        ui.label(tl!("No recovery copies."));
    }
    let busy = app.session.recovery_busy();
    crate::rtl::grid(ui, egui::Grid::new("recovery_documents").min_col_width(180.0).spacing(vec2(24.0, 16.0)), |ui| {
        if !documents.is_empty() {
            ui.strong(tl!("Document"));
            ui.strong(tl!("Recovery copy"));
            ui.end_row();
        }
        for doc in documents {
            ui.label(&doc.name);
            ui.label(&doc.saved_at);
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(tl!("Restore")).clicked() {
                        let _ = app.run("file.recover", json!({"restore": doc.id}));
                    }
                    if ui.button(tl!("Discard…")).clicked() {
                        let _ = app.run("ui.recoveryDiscard", json!({"id": doc.id}));
                    }
                });
            });
            ui.end_row();
        }
    });
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        if ui.button(tl!("Continue without restoring")).clicked() {
            let _ = app.run("ui.backstage", json!({"value": false}));
            app.canvas.want_focus = true;
        }
        if ui.add_enabled(!busy && app.session.recovery_ready(), egui::Button::new(tl!("Refresh"))).clicked() {
            let _ = app.run("file.recover", json!({"refresh": true}));
        }
    });
}

/// Opens a side-menu page, as a click on it (or its keytip) does. Without a document only the
/// pages that work without one open.
pub(crate) fn go_to_page(app: &mut WordApp, id: &str) {
    if !app.has_document() && !works_without_document(id) {
        return;
    }
    match id {
        // A document without a file goes to the Save As page (as in Word) instead
        // of `file.save`, which would also open the native Save As dialog.
        // In the browser a save is a download, so it saves right away.
        "save" if app.session.path.is_none() && app.services.download.is_none() => {
            app.ui.backstage_page = "saveAs".into();
        }
        "save" => {
            let r = app.run("file.save", json!({}));
            if r.is_ok_and(|v| v.get("saved").and_then(serde_json::Value::as_bool) == Some(true) || v.get("downloaded").is_some()) {
                app.ui.backstage = false;
                app.canvas.want_focus = true;
            } else {
                app.ui.backstage_page = "saveAs".into();
            }
        }
        // Preferences opens at its top, on General.
        "options" => {
            app.ui.options_pane = "general".into();
            app.options_scroll = true;
            app.ui.backstage_page = "options".into();
        }
        "saveAs" => {
            app.ui.backstage_page = "saveAs".into();
        }
        // Not a page: `file.close` asks Save / Don't Save / Cancel first when there
        // are unsaved changes, and Cancel leaves the Backstage where it was.
        "close" => {
            let _ = app.run("file.close", json!({}));
        }
        _ => app.ui.backstage_page = id.into(),
    }
}

/// The Backstage pages that work while no document is open (#1129).
fn works_without_document(page: &str) -> bool {
    matches!(page, "home" | "new" | "open" | "options")
}

/// A page's title, as `nodalia_theme::office::page` draws it.
fn heading(ui: &mut Ui, s: &str) {
    ui.label(egui::RichText::new(tl!(s)).font(regular(28.0)));
    ui.add_space(18.0);
}

/// A section's heading on a page, as `nodalia_theme::office::section` draws it.
pub(crate) fn section_heading(ui: &mut Ui, s: &str) {
    ui.label(egui::RichText::new(tl!(s)).font(semibold(15.0)));
    ui.add_space(8.0);
}

/// Lays tiles out in rows that wrap at the page's width. egui's `horizontal_wrapped` never wraps a
/// tile that is its own nested layout, which left the gallery as one row cut off at the edge, so
/// the rows are built here from each tile's measured width.
fn tile_rows<T>(ui: &mut Ui, items: &[T], gap: Vec2, width: impl Fn(&Ui, &T) -> f32, mut draw: impl FnMut(&mut Ui, &T)) {
    let avail = ui.available_width();
    let mut start = 0;
    while start < items.len() {
        let mut end = start;
        let mut used = 0.0_f32;
        while let Some(item) = items.get(end) {
            let w = width(ui, item);
            if end > start && used + gap.x + w > avail {
                break;
            }
            used += if end > start { gap.x + w } else { w };
            end += 1;
        }
        if start > 0 {
            ui.add_space(gap.y);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap.x;
            for item in items.get(start..end).unwrap_or_default() {
                draw(ui, item);
            }
        });
        start = end;
    }
}

/// The width of a built-in template's tile: its caption if that is wider than the thumbnail.
fn template_tile_width(ui: &Ui, label: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(template_caption(label), regular(12.5), ui.visuals().text_color());
    galley.size().x.max(office::THUMB.x)
}

/// The first page of a built-in template as a texture, drawn once and kept.
fn template_page(app: &WordApp, ctx: &egui::Context, template: &str) -> Option<egui::TextureHandle> {
    let ppp = ctx.pixels_per_point();
    let lang = template_lang();
    let key = format!("tpl:{template}:{lang:?}:{ppp}");
    let region = app.session.region();
    ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::unique(&key))).or_else(|| {
        let mut s = letra_engine::Session::new(letra_doc::Document::new());
        // The blank tile shows the region's paper (#838).
        s.system_region = region;
        let _ = s.run("file.new", &json!({"template": template, "lang": lang_param(lang)}));
        let l = s.export_layout();
        let page = l.pages.first()?;
        let img = letra_render::render_page(&s.doc, page, 150.0 / page.w * ppp, &crate::canvas::screen_render_options());
        let px = img.to_straight();
        let h = ctx.load_texture(
            &key,
            egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &px),
            egui::TextureOptions::LINEAR,
        );
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(&key), h.clone()));
        Some(h)
    })
}

/// Makes a new document from a built-in template and closes File.
fn new_from(app: &mut WordApp, template: &str) {
    let _ = app.run("file.new", json!({"template": template, "lang": lang_param(template_lang())}));
    app.ui.backstage = false;
    app.canvas.want_focus = true;
}

/// Draws a template thumbnail and caption as one accessible button, lazily renders and caches a
/// region-aware page preview, and creates a document from the template on click.
fn template_tile(ui: &mut Ui, app: &mut WordApp, label: &str, template: &str) {
    let t = Tokens::get(ui.ctx());
    crate::rtl::vertical(ui, |ui| {
        // The thumbnail and its caption are one button named by the caption, so a screen reader
        // announces "Blank document, button" rather than unnamed text (#3176); the caption opens
        // the template too, as in Word.
        let caption = template_caption(label);
        let galley = ui.painter().layout_no_wrap(caption.clone(), regular(12.5), ui.visuals().text_color());
        let thumb = office::THUMB;
        let (tile, resp) = ui.allocate_exact_size(vec2(galley.size().x.max(thumb.x), thumb.y + 6.0 + galley.size().y), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), caption.as_str()));
        // The top of the page, in the landscape thumbnail every Nodalia office app's Home shows.
        // In a right-to-left interface the thumbnail and its caption share the tile's right edge (#6151).
        let flows = crate::rtl::on();
        let r = Rect::from_min_size(pos2(if flows { tile.max.x - thumb.x } else { tile.min.x }, tile.min.y), thumb);
        ui.painter().rect_filled(r, 6.0, egui::Color32::WHITE);
        let tex = template_page(app, ui.ctx(), template);
        if let Some(h) = tex {
            let [w, ht] = h.size();
            let v = if ht == 0 { 1.0 } else { (thumb.y / thumb.x * w as f32 / ht as f32).min(1.0) };
            let inner = r.shrink(1.0);
            ui.painter().with_clip_rect(inner).image(h.id(), inner, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, v)), egui::Color32::WHITE);
        }
        let edge = if resp.hovered() { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border) };
        ui.painter().rect_stroke(r, 6.0, edge, egui::StrokeKind::Inside);
        let caption_x = if flows { r.max.x - galley.size().x } else { r.min.x };
        ui.painter().galley(pos2(caption_x, r.max.y + 6.0), galley, ui.visuals().text_color());
        if resp.clicked() {
            new_from(app, template);
        }
    });
}

/// The `lang` value `file.new` takes for a template language.
fn lang_param(lang: letra_engine::sample::Lang) -> &'static str {
    lang.pick("en", "es")
}

/// The built-in templates in gallery order: English label and the `file.new` template id.
fn templates() -> Vec<(&'static str, &'static str)> {
    letra_engine::sample::TEMPLATES.iter().map(|t| (t.en, t.id)).collect()
}

/// The language built-in templates are written in: Spanish in a Spanish interface, else English.
fn template_lang() -> letra_engine::sample::Lang {
    letra_engine::sample::Lang::parse(crate::i18n::current().code())
}

/// A built-in template's name as shown: its own Spanish name in a Spanish interface, otherwise
/// the interface catalog's translation of the English one.
fn template_caption(label: &str) -> String {
    match letra_engine::sample::TEMPLATES.iter().find(|t| t.en == label) {
        Some(t) if template_lang() == letra_engine::sample::Lang::Es => t.es.to_string(),
        _ => crate::i18n::tc("template", label).to_string(),
    }
}

/// The ways to start on Home (the rest are on New).
const HOME_TEMPLATES: [&str; 4] = ["blank", "letter", "report", "resume"];

/// The templates whose English or translated label, or id, contains `query` (case-insensitive;
/// the id lets "resume" find "Résumé"); all of them for an empty query.
fn matching_templates(query: &str) -> Vec<(&'static str, &'static str)> {
    let q = query.trim().to_lowercase();
    templates()
        .into_iter()
        .filter(|(label, id)| {
            q.is_empty() || id.contains(&q) || label.to_lowercase().contains(&q) || template_caption(label).to_lowercase().contains(&q)
        })
        .collect()
}

/// Home: the last document, large, to carry on with; a few ways to start a new one; the recent
/// documents as a table with a search field (`nodalia_theme::office_home`, the page the Nodalia
/// office apps share).
fn home_page(app: &mut WordApp, ui: &mut Ui) {
    let words = office_home::words(crate::i18n::current().code());
    let look = look(ui);
    let recent: Vec<String> = app.ui.recent.iter().take(app.ui.recent_shown()).cloned().collect();
    let note = ui.ctx().data(|d| d.get_temp::<String>(open_error_id())).unwrap_or_default();
    app.recent_thumbs.set_enabled(app.ui.recent_thumbnails);
    let pages = HOME_TEMPLATES.map(|id| {
        let page = if id == "blank" { None } else { template_page(app, ui.ctx(), id) };
        move |painter: &egui::Painter, r: Rect| {
            let Some(h) = &page else { return };
            let [w, ht] = h.size_vec2().into();
            let v = if ht > 0.0 { (r.height() / r.width() * w / ht).min(1.0) } else { 1.0 };
            painter.image(h.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, v)), egui::Color32::WHITE);
        }
    });
    let names = HOME_TEMPLATES.map(|id| templates().into_iter().find(|t| t.1 == id).map(|t| template_caption(t.0)).unwrap_or_default());
    let details = [words.blank, words.letter, words.report, words.resume_doc];
    let mut starts = Vec::with_capacity(HOME_TEMPLATES.len());
    for (((id, name), detail), page) in HOME_TEMPLATES.iter().zip(&names).zip(details).zip(&pages) {
        let draw: Option<&office_home::Draw> = if *id == "blank" { None } else { Some(page) };
        starts.push(office_home::Start { name, detail, draw });
    }
    let home = office_home::Home {
        starts: &starts,
        recent: &recent,
        note: &note,
        rtl: crate::rtl::flows(ui),
        isolate: crate::i18n::isolate,
        ..office_home::Home::new(words, office_home::Shape::Page)
    };
    let mut state = std::mem::take(&mut app.home);
    let thumbs = &mut app.recent_thumbs;
    let shown =
        office_home::home(ui, &look, &home, &mut state, &mut |ctx, path, large| if large { thumbs.large(ctx, path) } else { thumbs.get(ctx, path) });
    app.home = state;
    for (i, row) in &shown.rows {
        // The row names the file; a screen reader gets its place too, unless the name already says it.
        let Some(path) = recent.get(*i) else { continue };
        ui.ctx().accesskit_node_builder(row.id, |node| {
            if !node.label().is_some_and(|l| l.contains(path.as_str())) {
                node.set_description(crate::i18n::isolate_path(path));
            }
        });
    }
    let Some(act) = shown.act else { return };
    let path = |i: usize| recent.get(i).map_or("", String::as_str);
    let opened = match act {
        office_home::Act::Open(i) => open_recent(app, path(i)),
        office_home::Act::OpenCopy(i) => open_copy(app, path(i)),
        office_home::Act::Remove(i) => {
            let _ = app.run("ui.recentRemove", json!({"path": path(i)}));
            return;
        }
        office_home::Act::Start(i) => {
            if let Some(id) = HOME_TEMPLATES.get(i) {
                new_from(app, id);
            }
            return;
        }
        office_home::Act::Templates => {
            app.ui.backstage_page = "new".into();
            return;
        }
    };
    ui.ctx().data_mut(|d| d.insert_temp(open_error_id(), opened.err().unwrap_or_default()));
}

/// Opens the contents of the file at `path` as a new document that isn't saved yet: the file stays
/// as it is, and saving asks where to write.
fn open_copy(app: &mut WordApp, path: &str) -> Result<(), String> {
    app.run("file.newFromTemplate", json!({"path": path, "attach": false}))?;
    app.ui.backstage = false;
    app.canvas.want_focus = true;
    Ok(())
}

/// New: the whole template gallery with a search box, then the personal templates (#2852); no
/// Recent list (that is on Home and Open). The search covers both.
fn new_page(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    heading(ui, "New");
    let id = app.window_id("backstage_template_search");
    let mut query = ui.ctx().data(|d| d.get_temp::<String>(id)).unwrap_or_default();
    let search = ui.add(egui::TextEdit::singleline(&mut query).hint_text(tl!("Search for templates")).desired_width(360.0));
    if search.changed() {
        ui.ctx().data_mut(|d| d.insert_temp(id, query.clone()));
    }
    ui.add_space(18.0);
    let found = matching_templates(&query);
    let (folder, personal) = personal_templates(app, ui);
    let personal_found = matching_personal(&query, &personal);
    if found.is_empty() && personal_found.is_empty() {
        ui.label(egui::RichText::new(tl!("No templates match your search.")).color(t.text_dim));
        return;
    }
    if !found.is_empty() {
        tile_rows(
            ui,
            &found,
            vec2(18.0, 18.0),
            |ui, (label, _)| template_tile_width(ui, label),
            |ui, (label, template)| template_tile(ui, app, label, template),
        );
    }
    // Personal: the user templates folder's templates; a folder per category, as in Word.
    let Some(folder) = folder else { return };
    if !query.trim().is_empty() && personal_found.is_empty() {
        return;
    }
    ui.add_space(24.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tl!("Personal")).font(semibold(16.0)));
        ui.add_space(8.0);
        if ui.small_button(tl!("Refresh")).on_hover_text(folder.to_string_lossy()).clicked() {
            refresh_personal_templates(ui.ctx());
        }
    });
    ui.add_space(8.0);
    let error = ui.ctx().data(|d| d.get_temp::<String>(personal_error_id())).unwrap_or_default();
    if !error.is_empty() {
        ui.label(egui::RichText::new(error).color(ui.visuals().error_fg_color));
        ui.add_space(6.0);
    }
    if personal.is_empty() {
        ui.label(egui::RichText::new(tl!("Templates you save in your templates folder show up here.")).color(t.text_dim));
        ui.label(egui::RichText::new(folder.to_string_lossy()).font(regular(11.5)).color(t.text_dim));
        return;
    }
    let mut categories: Vec<&str> = Vec::new();
    for p in &personal_found {
        if !categories.contains(&p.category.as_str()) {
            categories.push(&p.category);
        }
    }
    for category in categories {
        if !category.is_empty() {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(category).font(medium(13.5)).color(t.text));
            ui.add_space(6.0);
        }
        let in_category: Vec<&PersonalTemplate> = personal_found.iter().filter(|p| p.category == category).collect();
        tile_rows(ui, &in_category, vec2(18.0, 18.0), |_, _| 150.0, |ui, p| personal_tile(ui, app, p));
    }
}

/// A personal template: what the gallery needs of a [`PersonalTemplate`] listing entry.
type PersonalTemplate = letra_engine::cmd::user_templates::PersonalTemplate;

/// The templates folder setting and listing File › New shows, and the pass it was last shown in.
#[derive(Clone)]
struct PersonalListing {
    key: (Option<String>, Option<std::path::PathBuf>),
    pass: u64,
    folder: Option<std::path::PathBuf>,
    templates: Vec<PersonalTemplate>,
}

/// Stable storage id for the personal-template listing cache.
fn personal_listing_id() -> egui::Id {
    egui::Id::unique("backstage_personal_templates")
}

#[cfg(test)]
thread_local! {
    /// How many times this thread has listed the templates folder (tests check it isn't every frame).
    static PERSONAL_LISTINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The user templates folder and its templates (#2852). The folder is read when New is shown (so
/// a template saved meanwhile, or a folder chosen in Options, appears), when its setting changes
/// and on Refresh; never on every frame, as reading a big or synced folder would stall the window.
/// A folder that isn't there lists nothing.
fn personal_templates(app: &WordApp, ui: &Ui) -> (Option<std::path::PathBuf>, Vec<PersonalTemplate>) {
    let key = (app.session.prefs.user_templates_folder.clone(), app.services.templates_dir.clone());
    let pass = ui.ctx().cumulative_pass_nr();
    let cached = ui.ctx().data(|d| d.get_temp::<PersonalListing>(personal_listing_id()));
    // Still on New since the last pass: the listing stands.
    if let Some(mut l) = cached
        && l.key == key
        && l.pass.saturating_add(1) >= pass
    {
        l.pass = pass;
        let out = (l.folder.clone(), l.templates.clone());
        ui.ctx().data_mut(|d| d.insert_temp(personal_listing_id(), l));
        return out;
    }
    let folder = app.user_templates_dir();
    let templates = match &folder {
        Some(f) if f.is_dir() => {
            #[cfg(test)]
            PERSONAL_LISTINGS.with(|n| n.set(n.get().saturating_add(1)));
            letra_engine::cmd::user_templates::list_templates(&f.to_string_lossy()).map(|l| l.templates).unwrap_or_else(|e| {
                log::debug!("personal templates: {e}");
                Vec::new()
            })
        }
        _ => Vec::new(),
    };
    let l = PersonalListing { key, pass, folder: folder.clone(), templates: templates.clone() };
    ui.ctx().data_mut(|d| d.insert_temp(personal_listing_id(), l));
    (folder, templates)
}

/// Read the templates folder again on the next pass (File › New › Personal's Refresh).
fn refresh_personal_templates(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<PersonalListing>(personal_listing_id()));
    ctx.request_repaint();
}

/// The personal templates whose name, title or category contains `query` (case-insensitive);
/// all of them for an empty query.
fn matching_personal(query: &str, list: &[PersonalTemplate]) -> Vec<PersonalTemplate> {
    let q = query.trim().to_lowercase();
    let has = |s: &str| s.to_lowercase().contains(&q);
    list.iter().filter(|p| q.is_empty() || has(&p.label) || has(&p.category) || p.title.as_deref().is_some_and(has)).cloned().collect()
}

/// A personal template's tile: a page with the template mark (no thumbnail) and its name; a
/// click makes a new document from it.
fn personal_tile(ui: &mut Ui, app: &mut WordApp, p: &PersonalTemplate) {
    let t = Tokens::get(ui.ctx());
    crate::rtl::vertical(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_max_width(150.0);
        let (r, resp) = ui.allocate_exact_size(vec2(150.0, 194.0), Sense::click());
        ui.painter().rect(
            r,
            2.0,
            egui::Color32::WHITE,
            Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { t.accent } else { t.border_strong }),
            egui::StrokeKind::Inside,
        );
        let mark = egui::Color32::from_gray(150);
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(44.0, 44.0)), "documentTemplate", mark, t.accent);
        let resp = resp.on_hover_text(&p.path);
        let caption = ui.add(egui::Label::new(egui::RichText::new(&p.label).font(regular(12.5))).truncate().sense(Sense::click()));
        if resp.clicked() || caption.clicked() {
            let failed = open_personal(app, &p.path).err();
            ui.ctx().data_mut(|d| d.insert_temp(personal_error_id(), failed.unwrap_or_default()));
        }
    });
}

/// Make a new document from the personal template at `path` and close File; a template that
/// can't be read keeps File open so the gallery can say why.
fn open_personal(app: &mut WordApp, path: &str) -> Result<(), String> {
    app.run("file.newFromTemplate", json!({"path": path}))?;
    app.ui.backstage = false;
    app.canvas.want_focus = true;
    Ok(())
}

/// Stable storage id for the personal-template listing error.
fn personal_error_id() -> egui::Id {
    egui::Id::unique("backstage_personal_error")
}

/// How the × of a recent row is drawn (#2716): not at all while nothing is hovered, dimmed while
/// the row is, and with the stronger fill only when the pointer is on the × itself.
#[derive(Debug, PartialEq, Eq)]
enum RemoveCue {
    Hidden,
    Dim,
    Strong,
}

fn remove_cue(row_active: bool, x_active: bool) -> RemoveCue {
    if x_active {
        RemoveCue::Strong
    } else if row_active {
        RemoveCue::Dim
    } else {
        RemoveCue::Hidden
    }
}

/// Width of the × that sits at the trailing end of a recent row (#2716).
const REMOVE_W: f32 = 28.0;

/// The room a recent document's first page has in its row.
const RECENT_PAGE: egui::Vec2 = vec2(40.0, 48.0);

/// Draws the Recent documents list, distinguishes duplicate names by path for screen readers, and
/// stores an open failure in this page's temporary state.
fn open_list(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    section_heading(ui, "Recent");
    let error = ui.ctx().data(|d| d.get_temp::<String>(open_error_id())).unwrap_or_default();
    if !error.is_empty() {
        ui.label(egui::RichText::new(error).color(ui.visuals().error_fg_color));
        ui.add_space(6.0);
    }
    if app.ui.recent.is_empty() {
        ui.label(egui::RichText::new(tl!("Documents you open will show up here.")).color(t.text_dim));
    }
    let shown = app.ui.recent.iter().take(app.ui.recent_shown()).cloned().collect::<Vec<_>>();
    let file_name = |p: &str| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(p.to_string());
    let names = shown.iter().map(|p| file_name(p)).collect::<Vec<_>>();
    let (mut focused, mut hovered) = (None, None);
    use egui::epaint::text::TextDirection;
    app.recent_thumbs.set_enabled(app.ui.recent_thumbnails);
    // With thumbnails every row leaves a page's room at its start, drawn or not, so the list does
    // not move as they arrive.
    let (row_h, lead) = if app.ui.recent_thumbnails { (RECENT_PAGE.y + 8.0, RECENT_PAGE.x + 8.0) } else { (44.0, 40.0) };
    for (p, name) in shown.iter().zip(&names) {
        // #2716: each row carries its own Remove, as Word's context menu does. The × is a button
        // of its own at the trailing end, so it never opens the document; clicking the rest of the
        // row opens it as before.
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(office::CONTENT_WIDTH) - REMOVE_W, row_h), Sense::click());
        // Two documents with the same file name are told apart by their path, as on screen.
        let twin = names.iter().filter(|n| *n == name).count() > 1;
        let spoken = if twin { format!("{name}, {p}") } else { name.clone() };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &spoken));
        // Only one row shows its path as a tooltip, so every row gives a screen reader the path
        // itself, unless its label already says it.
        if !twin {
            ui.ctx().accesskit_node_builder(resp.id, |node| node.set_description(crate::i18n::isolate_path(p)));
        }
        if resp.has_focus() {
            focused = Some((resp.clone(), p));
        }
        if resp.hovered() {
            hovered = Some((resp.clone(), p));
            ui.painter().rect_filled(r, theme::CONTROL_RADIUS, t.hover);
        }
        // Names and paths are set apart (a right-to-left line would scramble their marks and
        // folders) and the row starts at the side reading starts from.
        let rtl = crate::rtl::on();
        let middle = pos2(crate::rtl::lead_x(rtl, r, lead / 2.0), r.center().y);
        // Only rows in view ask for theirs, so a long list draws no page nobody looks at.
        let thumb = if ui.is_rect_visible(r) { app.recent_thumbs.get(ui.ctx(), p) } else { None };
        if let Some((texture, size)) = thumb {
            let size = size * (RECENT_PAGE.x / size.x).min(RECENT_PAGE.y / size.y);
            let page = Rect::from_center_size(middle, size);
            let whole = Rect::from_min_max(egui::Pos2::ZERO, pos2(1.0, 1.0));
            ui.painter().image(texture, page, whole, egui::Color32::WHITE);
            // White paper on a light window needs an edge.
            ui.painter().rect_stroke(page, 0.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Outside);
        } else {
            icons::paint_ndl(ui.painter(), Rect::from_center_size(middle, vec2(20.0, 20.0)), "file-text", t.accent_text);
        }
        let side = crate::rtl::lead_center(rtl);
        // A wide row on Home can push the row past the visible area at small window sizes, so the
        // text stops at the visible edge and its ellipsis stays in view. Only its far end does: it
        // starts at the row's start, in view or not.
        let clip = ui.clip_rect();
        let room = if rtl { r.max.x - r.min.x.max(clip.min.x) } else { r.max.x.min(clip.max.x) - r.min.x };
        let text_w = (room - lead - 10.0).max(0.0);
        let fit = |text: String, direction: TextDirection, font: egui::FontId, color: egui::Color32, y: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
            job.direction = direction;
            job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
            let g = ui.painter().layout_job(job);
            let at = side.anchor_size(pos2(crate::rtl::lead_x(rtl, r, lead + 2.0), y), g.size()).min;
            ui.painter().galley(at, g, color);
        };
        // An isolate hides a right-to-left name's direction from its line, which would put the
        // ellipsis beside the name's first letters.
        let direction = if letra_doc::bidi::first_strong_is_rtl(name) { TextDirection::RightToLeft } else { TextDirection::Auto };
        fit(crate::i18n::isolate(name), direction, regular(13.5), t.text, r.center().y - 8.0);
        fit(crate::i18n::isolate_path(p), TextDirection::Auto, regular(11.5), t.text_dim, r.center().y + 9.0);
        let xr = Rect::from_min_max(pos2(r.max.x + 2.0, r.min.y + 4.0), pos2(r.max.x + REMOVE_W, r.max.y - 4.0));
        // Right-to-left: the × sits on the left, past the row's trailing edge.
        let xr = if rtl { xr.translate(vec2(-(r.width() + REMOVE_W + 2.0), 0.0)) } else { xr };
        let xresp = ui.interact(xr, ui.scope_id().with(("recent-remove", &p)), Sense::click());
        xresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tl!("Remove from list")));
        // The × shows (dimmed) as soon as the row or the × is hovered or focused, so the Remove can
        // be found; only the × itself gets the stronger fill and full-strength glyph.
        match remove_cue(resp.hovered() || resp.has_focus(), xresp.hovered() || xresp.has_focus()) {
            RemoveCue::Hidden => {}
            RemoveCue::Dim => {
                ui.painter().text(xr.center(), egui::Align2::CENTER_CENTER, "×", medium(15.0), t.text_dim);
            }
            RemoveCue::Strong => {
                ui.painter().rect_filled(xr, 4.0, t.hover);
                ui.painter().text(xr.center(), egui::Align2::CENTER_CENTER, "×", medium(15.0), t.text);
            }
        }
        if resp.clicked() {
            let failed = open_recent(app, p).err();
            ui.ctx().data_mut(|d| d.insert_temp(open_error_id(), failed.unwrap_or_default()));
        }
        if xresp.clicked() {
            let _ = app.run("ui.recentRemove", json!({"path": p}));
        }
    }
    if app.ui.recent.iter().take(app.ui.recent_shown()).next().is_some()
        && ui.add(egui::Button::new(egui::RichText::new(tl!("Clear all")).font(medium(13.0)))).clicked()
    {
        let _ = app.run("ui.recentClear", json!({}));
    }
    // A row shows a name and a path that may not fit: the path in full is its tooltip, for the
    // hovered row or, after a key press, the focused one. egui shows one tooltip per layer, so
    // only one of them is drawn, and the focus tooltip lets the pointer through to the rows below.
    let keyboard = recent_keyboard_last(ui);
    match (focused, hovered) {
        (Some((resp, p)), hovered) if keyboard || hovered.is_none() => {
            egui::Tooltip::for_widget(&resp).show(|ui| ui.label(crate::i18n::isolate_path(p)));
        }
        (_, Some((resp, p))) => {
            resp.on_hover_text(crate::i18n::isolate_path(p));
        }
        _ => {}
    }
}

/// Was a key pressed more recently than the pointer moved? Kept across passes, so a focused
/// Recent row keeps its tooltip while the pointer rests on another row.
fn recent_keyboard_last(ui: &Ui) -> bool {
    let id = egui::Id::unique("backstage_recent_keyboard_last");
    let now = ui.input(|i| {
        if i.pointer.delta() != egui::Vec2::ZERO {
            Some(false)
        } else if i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })) {
            Some(true)
        } else {
            None
        }
    });
    match now {
        Some(keyboard) => {
            ui.ctx().data_mut(|d| d.insert_temp(id, keyboard));
            keyboard
        }
        None => ui.ctx().data(|d| d.get_temp(id)).unwrap_or(false),
    }
}

/// Stable storage id for the Recent list's open error.
fn open_error_id() -> egui::Id {
    egui::Id::unique("backstage_open_error")
}

/// Drop the Recent list's open error once File is closed, so it doesn't come back next time.
pub(crate) fn forget_open_error(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<String>(open_error_id());
        d.remove::<String>(personal_error_id());
    });
}

/// The Save As page's write-failure message ([`WordApp::fail_save_as`]): this page's own
/// render loop skips the status bar, so a failed write (no permission, disk full, a bad path)
/// needs its own place to say why, or the page just sits there with a Browse… button and no clue.
pub(crate) fn save_as_error_id() -> egui::Id {
    egui::Id::unique("backstage_save_as_error")
}

/// Drop the Save As page's error once File is closed or a later save succeeds, so it doesn't
/// come back next time.
pub(crate) fn forget_save_as_error(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<String>(save_as_error_id()));
}

/// Open a file from the Recent list. A file that can't be opened (deleted, moved, unreadable)
/// leaves File open so the list can say why, rather than closing it on a greyed-out window.
pub(crate) fn open_recent(app: &mut WordApp, path: &str) -> Result<(), String> {
    app.open_file(path, None)?;
    app.ui.backstage = false;
    app.canvas.want_focus = true;
    Ok(())
}

fn open_page(app: &mut WordApp, ui: &mut Ui) {
    heading(ui, "Open");
    if primary(ui, "folder", tl!("Browse…")).clicked() {
        let _ = app.run("ui.openFileDialog", json!({}));
    }
    // Linux and the BSDs (#576): the system dialog needs a file chooser portal or zenity; when it
    // doesn't show up, Letra's own browser is always one click away.
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    if quiet(ui, "folder", tl!("Browse in Letra…"))
        .on_hover_text(tl!("Open a file with Letra's own browser when the system file dialog doesn't appear."))
        .clicked()
    {
        let _ = app.run("ui.fileBrowser", json!({}));
    }
    ui.add_space(18.0);
    open_list(app, ui);
}

/// Save As: Browse… asks where to save. It has no recent-documents list: clicking one of those
/// opens it, which is not what Save As is for.
fn save_as_page(app: &mut WordApp, ui: &mut Ui) {
    heading(ui, "Save As");
    let error = ui.ctx().data(|d| d.get_temp::<String>(save_as_error_id())).unwrap_or_default();
    if !error.is_empty() {
        ui.label(egui::RichText::new(&error).color(ui.visuals().error_fg_color));
        ui.add_space(6.0);
    }
    summary(app, ui);
    if primary(ui, "folder", tl!("Browse…")).clicked() {
        app.save_as_dialog();
    }
    // Linux and the BSDs (#3535): Letra's own browser when the system dialog doesn't appear.
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    if quiet(ui, "folder", tl!("Browse in Letra…")).clicked() {
        let _ = app.run("ui.fileBrowser", json!({"purpose": "save"}));
    }
    // A Word template in the user templates folder, which File › New lists under Personal (#2852).
    ui.add_space(8.0);
    if quiet(ui, "save-as", tl!("Save as Word Template…"))
        .on_hover_text(tl!("Saves a .dotx template in your templates folder. It shows up in File › New under Personal."))
        .clicked()
    {
        let _ = app.run("ui.saveAsTemplate", json!({}));
    }
}

fn info_page(app: &mut WordApp, ui: &mut Ui) {
    heading(ui, "Info");
    summary(app, ui);
    let info = app.session.run("file.info", &json!({})).unwrap_or_default();
    // Properties at the reading start, so at the right in a mirrored interface, Statistics after.
    let (first, second) = if crate::rtl::on() { (1, 0) } else { (0, 1) };
    ui.columns(2, |cols| {
        crate::rtl::root(&mut cols[first], |ui| info_properties(app, ui, &info));
        crate::rtl::root(&mut cols[second], |ui| info_statistics(ui, &info));
    });
}

fn info_properties(app: &mut WordApp, ui: &mut Ui, info: &serde_json::Value) {
    ui.label(egui::RichText::new(tl!("Properties")).font(semibold(15.0)));
    // The fields edit a copy of the document's properties that is read afresh every frame,
    // so each change goes into the document as it is typed (#260): waiting for the field to
    // lose focus dropped the keystrokes, and leaving File with Escape never loses it at all.
    // The keystrokes of one visit to a field are a single undo step.
    let mut props = app.session.doc.core.clone();
    let mut edited = None;
    let mut focused = None;
    crate::rtl::Table::new("props").columns(2).spacing(vec2(12.0, 6.0)).show(ui, |t| {
        for (l, v) in [
            ("Title", &mut props.title),
            ("Subject", &mut props.subject),
            ("Author", &mut props.creator),
            ("Keywords", &mut props.keywords),
            ("Category", &mut props.category),
        ] {
            t.row(|r| {
                let label = r.cell(|ui| ui.label(tl!(l)));
                let field = r.cell(|ui| ui.add(egui::TextEdit::singleline(v).id_salt(("info-prop", l))).labelled_by(label.id));
                if field.changed() {
                    edited = Some(l);
                }
                if field.has_focus() {
                    focused = Some(l);
                }
            });
        }
    });
    if let Some(field) = edited {
        if app.info_editing == Some((field, app.session.rev())) {
            app.session.join_next_undo();
        }
        let ok = app.run("file.properties", json!({"title": props.title, "subject": props.subject, "author": props.creator, "keywords": props.keywords, "category": props.category})).is_ok();
        app.info_editing = ok.then(|| (field, app.session.rev()));
    }
    if focused != app.info_editing.map(|(f, _)| f) {
        app.info_editing = None;
    }
    // Advanced Properties › Custom (#2982): view and edit the document's custom properties.
    ui.add_space(6.0);
    if quiet(ui, "", tl!("Advanced Properties…")).on_hover_text(tl!("View and edit the document's custom properties.")).clicked() {
        let _ = app.run("ui.dialog", json!({"name": "customProperties"}));
    }
    // Protect Document › Encrypt with Password (#55).
    ui.add_space(18.0);
    ui.label(egui::RichText::new(tl!("Protect Document")).font(semibold(15.0)));
    let encrypted = info.get("encrypted").and_then(|v| v.as_bool()).unwrap_or(false);
    let note = if encrypted {
        tl!("A password is required to open this document.")
    } else {
        tl!("Anyone can open this document. Encrypt it with a password to keep it private.")
    };
    // A column justifies what is in it, which stretches the spaces of a note that wraps.
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| ui.label(note));
    ui.horizontal(|ui| {
        let label = if encrypted { tl!("Change Password…") } else { tl!("Encrypt with Password…") };
        if quiet(ui, "lock", label).clicked() {
            let _ = app.run("file.encrypt", json!({}));
        }
        if encrypted && quiet(ui, "", tl!("Remove Password")).clicked() {
            let _ = app.run("file.encrypt", json!({"password": null}));
        }
    });
}

fn info_statistics(ui: &mut Ui, info: &serde_json::Value) {
    ui.label(egui::RichText::new(tl!("Statistics")).font(semibold(15.0)));
    for (l, k) in [("Pages", "pages"), ("Words", "words"), ("Paragraphs", "paragraphs"), ("Sections", "sections"), ("Comments", "comments")] {
        ui.label(format!("{}: {}", tl!(l), info.get(k).map(|v| v.to_string()).unwrap_or_default()));
    }
    let path = info.get("path").and_then(|v| v.as_str()).unwrap_or(tl!("Not saved yet"));
    // A path reads left to right whatever its folders are called, so it is a label of its own
    // beside the words around it (one right-to-left line would swap its folders), and a long
    // one is cut short, the whole path on hover, rather than wrapped to strand its last part.
    let shown = crate::i18n::isolate_path(path);
    let template = tl!("Location: {path}");
    let (before, after) = template.split_once("{path}").unwrap_or((template, ""));
    // The columns start left to right, so the row's own direction is set: the words before the
    // path come first at the right edge, the path after them.
    let row = if crate::rtl::on() { egui::Layout::right_to_left(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Min) };
    ui.scope_builder(egui::UiBuilder::new().layout(row), |ui| {
        if !before.trim().is_empty() {
            ui.label(before.trim_end());
        }
        let font = egui::TextStyle::Body.resolve(ui.style());
        let room = ui.available_width() - if after.trim().is_empty() { 0.0 } else { 40.0 };
        let fitted = crate::theme::fit_text(ui.painter(), &shown, &font, 0.0, ui.visuals().text_color(), room);
        ui.label(fitted).on_hover_text(&shown);
        if !after.trim().is_empty() {
            ui.label(after.trim_start());
        }
    });
}

fn export_page(app: &mut WordApp, ui: &mut Ui) {
    if app.ui.backstage_page == "print" {
        heading(ui, "Print");
        // Print Markup (a print setting, as in Word): the comments beside each page.
        let mut markup = app.session.prefs.print_markup;
        if ui
            .checkbox(&mut markup, tl!("Print Markup"))
            .on_hover_text(tl!(
                "Comments beside each page and tracked changes in PDFs, prints and images; a comment list at the end of web pages, Markdown and text."
            ))
            .changed()
        {
            let _ = app.run("file.printMarkup", json!({"value": markup}));
        }
        ui.add_space(12.0);
        crate::print_page::show(app, ui);
        return;
    }
    heading(ui, "Export");
    summary(app, ui);
    ui.label(tl!("Save a copy in another format. Printing goes through a PDF you can print from any viewer."));
    ui.add_space(12.0);
    crate::print_page::export_formats(app, ui);
}

#[cfg(test)]
mod tests;
