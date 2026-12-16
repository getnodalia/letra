use super::tooltip::keytip_badge;
use super::{Color32, Rect, Response, Sense, Stroke, Tokens, Ui, vec2};

/// Word's standard colour grid (theme colours + tints, standard colours). Returns a picked hex.
pub fn color_grid(ui: &mut Ui, theme: &[letra_doc::Rgb]) -> Option<String> {
    let mut picked = None;
    ui.label(egui::RichText::new(tl!("Theme Colors")).small().weak());
    let base: Vec<letra_doc::Rgb> = theme.iter().take(10).copied().collect();
    let tint = |c: letra_doc::Rgb, k: f32| {
        let f = |v: u8| if k >= 0.0 { (v as f32 + (255.0 - v as f32) * k) as u8 } else { (v as f32 * (1.0 + k)) as u8 };
        letra_doc::Rgb(f(c.0), f(c.1), f(c.2))
    };
    let order = [1usize, 0, 3, 2, 4, 5, 6, 7, 8, 9];
    for k in [0.0f32, 0.8, 0.6, 0.4, -0.25, -0.5] {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, if k == 0.0 { 6.0 } else { 0.0 });
            for i in order {
                let Some(c) = base.get(i).copied() else { continue };
                let c = tint(c, k);
                if swatch(ui, c) {
                    picked = Some(c.hex());
                }
            }
        });
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!("Standard Colors")).small().weak());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 0.0);
        for hex in ["C00000", "FF0000", "FFC000", "FFFF00", "92D050", "00B050", "00B0F0", "0070C0", "002060", "7030A0"] {
            if let Some(c) = letra_doc::Rgb::parse(hex)
                && swatch(ui, c)
            {
                picked = Some(hex.to_string());
            }
        }
    });
    picked
}

fn hover_key() -> egui::Id {
    egui::Id::unique("wc_pick_hover")
}

/// Records the list entry or colour the pointer is over in this pass (one per pass; the last
/// drawn wins). [`take_hover`] reads it.
pub(crate) fn note_hover(ctx: &egui::Context, value: String) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(hover_key(), (pass, value)));
}

/// The entry noted by [`note_hover`] in this pass, if any; it is read once. Callers take before
/// drawing a list too, to drop what another widget noted.
pub(crate) fn take_hover(ctx: &egui::Context) -> Option<String> {
    let pass = ctx.cumulative_pass_nr();
    let seen = ctx.data_mut(|d| d.remove_temp::<(u64, String)>(hover_key()));
    seen.filter(|(p, _)| *p == pass).map(|(_, v)| v)
}

fn current_key() -> egui::Id {
    egui::Id::unique("wc_pick_current")
}

/// The colour (hex, or a name the menu uses) a palette marks as the one in effect; `None` marks
/// nothing. The caller sets it before drawing a menu and clears it after.
pub(crate) fn set_current_pick(ctx: &egui::Context, current: Option<String>) {
    ctx.data_mut(|d| match current {
        Some(c) => {
            d.insert_temp(current_key(), c);
        }
        None => d.remove::<String>(current_key()),
    });
}

pub(crate) fn current_pick(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(current_key()))
}

pub(crate) fn swatch(ui: &mut Ui, c: letra_doc::Rgb) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let t = Tokens::get(ui.ctx());
    if resp.hovered() {
        note_hover(ui.ctx(), c.hex());
    }
    // An edge keeps a dark colour apart from the dark menu and a light one from the light menu;
    // the colour in effect wears the accent ring.
    let selected = current_pick(ui.ctx()).is_some_and(|cur| cur.eq_ignore_ascii_case(&c.hex()));
    let pal = crate::theme::palette(if t.dark { nodalia_theme::Mode::Dark } else { nodalia_theme::Mode::Light });
    nodalia_theme::office_chrome::paint_swatch(
        ui.painter(),
        r.shrink(1.5),
        Color32::from_rgb(c.0, c.1, c.2),
        ui.visuals().window_fill,
        &pal,
        nodalia_theme::office_chrome::Swatch { hovered: resp.hovered(), selected },
    );
    resp.on_hover_text(format!("#{}", c.hex())).clicked()
}

/// A ribbon-style text field with a dropdown list. Returns a chosen/typed value; Enter commits
/// the typed text as is (the font size box relies on that: "1" must not become "10").
pub fn combo(
    ui: &mut Ui,
    id: &str,
    width: f32,
    current: &str,
    items: &[String],
    preview: Option<&dyn Fn(&mut Ui, &str) -> Response>,
) -> Option<String> {
    combo_impl(ui, ComboOptions { id, width, current, items, recent: &[], preview, search: false, tip: "", shown_as: None })
}

/// [`combo`] whose field and arrow show the hover hint `tip` (already translated).
pub fn combo_hint(
    ui: &mut Ui,
    id: &str,
    width: f32,
    current: &str,
    items: &[String],
    preview: Option<&dyn Fn(&mut Ui, &str) -> Response>,
    tip: &str,
) -> Option<String> {
    combo_impl(ui, ComboOptions { id, width, current, items, recent: &[], preview, search: false, tip, shown_as: None })
}

/// What [`font_combo`] returns when its list's last entry, Add Font…, is chosen (#582): the
/// caller runs `font.add`, which shows a file picker. Not a family name anyone can type.
pub const ADD_FONT: &str = "\u{1}font.add";

/// What [`font_combo`] returns when "Load System Installed Fonts…" is chosen on web: the
/// caller runs `font.loadSystem`.
pub const LOAD_SYSTEM_FONTS: &str = "\u{1}font.loadSystem";

/// The font box: a [`combo`] where typing lists the matching families under the field (#359).
/// Its list ends with Add Font… ([`ADD_FONT`]).
/// Up/Down move the highlight, Enter or a click applies the highlighted family ("arial" applies
/// "Arial"), Escape restores the current font. Text matching no family is applied as typed, as
/// Word allows fonts that are not installed.
pub fn font_combo(
    ui: &mut Ui,
    id: &str,
    width: f32,
    current: &str,
    items: &[String],
    preview: Option<&dyn Fn(&mut Ui, &str) -> Response>,
) -> Option<String> {
    combo_impl(ui, ComboOptions { id, width, current, items, recent: &[], preview, search: true, tip: tl!("Font"), shown_as: None })
}

/// [`font_combo`] with the `recent` families (most recent first) in a Recently Used Fonts
/// section above the list, then All Fonts, as in Word (#2068). The sections show when nothing is
/// typed; a query lists its matches only. Up/Down walk the recent entries, then the list; the
/// headings are skipped. A recent font that is no longer installed stays listed and is applied as
/// typed.
pub fn font_combo_with_recent(
    ui: &mut Ui,
    id: &str,
    width: f32,
    current: &str,
    items: &[String],
    recent: &[String],
    preview: Option<&dyn Fn(&mut Ui, &str) -> Response>,
) -> Option<String> {
    combo_impl(ui, ComboOptions { id, width, current, items, recent, preview, search: true, tip: tl!("Font"), shown_as: None })
}

/// [`font_combo_with_recent`] with a hover hint `tip` (already translated). With `shown_as`
/// (the families drawn instead of a `current` font that isn't installed) the box carries a
/// warning mark saying so.
pub struct FontComboOptions<'a> {
    pub id: &'a str,
    pub width: f32,
    pub current: &'a str,
    pub items: &'a [String],
    pub recent: &'a [String],
    pub preview: Option<&'a dyn Fn(&mut Ui, &str) -> Response>,
    pub tip: &'a str,
    pub shown_as: Option<&'a str>,
}

pub fn font_combo_with_recent_hint(ui: &mut Ui, options: FontComboOptions<'_>) -> Option<String> {
    combo_impl(
        ui,
        ComboOptions {
            search: true,
            id: options.id,
            width: options.width,
            current: options.current,
            items: options.items,
            recent: options.recent,
            preview: options.preview,
            tip: options.tip,
            shown_as: options.shown_as,
        },
    )
}

/// The hover note for a font that isn't installed, `shown_as` drawn instead.
fn missing_font_tip(font: &str, shown_as: &str) -> String {
    crate::i18n::fmt(
        tl!(
            "{font} isn't installed on this computer, so its text is shown in {shown}. Line breaks and page count can differ from where the document was made. If you have the font file, add it with Add Font… at the end of this list."
        ),
        &[("font", font), ("shown", shown_as)],
    )
}

struct ComboOptions<'a> {
    id: &'a str,
    width: f32,
    current: &'a str,
    items: &'a [String],
    recent: &'a [String],
    preview: Option<&'a dyn Fn(&mut Ui, &str) -> Response>,
    search: bool,
    tip: &'a str,
    /// See [`FontComboOptions::shown_as`].
    shown_as: Option<&'a str>,
}

/// Indices of the `items` matching `query`, ignoring case: exact matches, then the names starting
/// with it, then those containing it, each group in list order. A blank query matches everything.
pub fn font_matches(query: &str, items: &[String]) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..items.len()).collect();
    }
    let (mut exact, mut prefix, mut inner) = (Vec::new(), Vec::new(), Vec::new());
    for (i, it) in items.iter().enumerate() {
        let name = it.to_lowercase();
        if name == q {
            exact.push(i);
        } else if name.starts_with(&q) {
            prefix.push(i);
        } else if name.contains(&q) {
            inner.push(i);
        }
    }
    exact.extend(prefix);
    exact.extend(inner);
    exact
}

/// Draws an editable or searchable combo box: the Nodalia Office one (`nodalia_theme::office_combo`,
/// shared with Celdas and Lámina), with Letra's font entries (recent fonts, Add Font…, the
/// previews and the missing-font mark) mapped onto it. Returns the chosen or committed text.
fn combo_impl(ui: &mut Ui, options: ComboOptions<'_>) -> Option<String> {
    let ComboOptions { id, width, current, items, recent, preview, search, tip, shown_as } = options;
    let add_font = tl!("Add Font…");
    #[cfg(target_arch = "wasm32")]
    let actions = [(ADD_FONT, add_font), (LOAD_SYSTEM_FONTS, tl!("Load System Installed Fonts…"))];
    #[cfg(not(target_arch = "wasm32"))]
    let actions = [(ADD_FONT, add_font)];
    let note = shown_as.filter(|_| !current.is_empty()).map(|shown| missing_font_tip(current, shown));
    let mut combo = nodalia_theme::office_combo::Combo::new(id, width, current, items);
    combo.search = search;
    combo.recent = recent;
    combo.recent_heading = tl!("Recently Used Fonts");
    combo.all_heading = tl!("All Fonts");
    if search {
        combo.actions = &actions;
        combo.list_width = width.max(260.0);
    }
    combo.hint = tip;
    let arrow_name = crate::i18n::fmt(tl!("{name} options"), &[("name", tip)]);
    combo.arrow_label = &arrow_name;
    combo.warning = note.as_deref();
    combo.preview = preview;
    let ctx = ui.ctx().clone();
    let note = |v: &str| note_hover(&ctx, v.to_string());
    combo.on_hover = Some(&note);
    let (out, resp) = nodalia_theme::office_combo::show(ui, combo);
    keytip_badge(ui, resp.rect, "combo", id);
    out
}

/// Height of a row drawn by a combo's preview closure (`Previews::font_preview_fn`'s entries).
pub const COMBO_PREVIEW_ROW_H: f32 = 24.0;

/// A combo's scrolling list. Only the rows in view are built: the font menu lists every installed
/// family and each preview loads that font, so building all rows loaded every font on the system
/// (gigabytes on large font collections) and froze the app (#121).
pub fn combo_list(ui: &mut Ui, width: f32, current: &str, items: &[String], preview: Option<&dyn Fn(&mut Ui, &str) -> Response>) -> Option<String> {
    list_rows(
        ui,
        RowListOptions {
            width,
            current,
            n: items.len(),
            row: &|k| items.get(k).map(Row::Item),
            highlight: None,
            scroll: None,
            preview,
            recent_rows: 0,
        },
    )
    .0
}

/// A row of a combo's list: an entry.
pub(super) enum Row<'a> {
    Item(&'a String),
}

/// The rows `range` of a combo's list, in `ui`'s scroll area. Returns the clicked item.
struct RowDrawOptions<'rows, 'text> {
    width: f32,
    current: &'text str,
    range: std::ops::Range<usize>,
    row: &'rows dyn Fn(usize) -> Option<Row<'text>>,
    highlight: Option<usize>,
    preview: Option<&'rows dyn Fn(&mut Ui, &str) -> Response>,
    row_height: f32,
    /// How many recent families head the list (0 without the section).
    recent_rows: usize,
}

fn draw_rows(ui: &mut Ui, options: RowDrawOptions<'_, '_>) -> Option<String> {
    let RowDrawOptions { width, current, range, row, highlight, preview, row_height: row_h, recent_rows } = options;
    let mut out = None;
    let tokens = Tokens::get(ui.ctx());
    let (fill, accent) = (tokens.checked, tokens.accent);
    ui.set_min_width(width + 60.0);
    // A family in Recently Used is marked there only: marked again under All Fonts it would look as
    // if two were chosen.
    let current_is_recent = (1..=recent_rows).any(|k| matches!(row(k), Some(Row::Item(r)) if r == current));
    for k in range {
        let it = match row(k) {
            Some(Row::Item(it)) => it,
            None => continue,
        };
        let lit = highlight == Some(k);
        let clicked = match preview {
            Some(p) => {
                if lit {
                    let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), row_h));
                    ui.painter().rect_filled(r, 3.0, fill);
                }
                let in_all_fonts = recent_rows > 0 && k > recent_rows.saturating_add(1);
                if it == current && !(in_all_fonts && current_is_recent) {
                    let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), row_h));
                    ui.painter().rect_filled(r, 3.0, fill);
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, row_h)), 1.5, accent);
                }
                let resp = p(ui, it);
                if resp.hovered() {
                    note_hover(ui.ctx(), it.clone());
                }
                resp.clicked()
            }
            None => {
                let resp = ui.selectable_label(if highlight.is_some() { lit } else { it == current }, it.as_str());
                if resp.hovered() {
                    note_hover(ui.ctx(), it.clone());
                }
                resp.clicked()
            }
        };
        if clicked {
            out = Some(it.clone());
        }
    }
    out
}

/// The rows of [`combo_list`], virtualised, for `n` rows fetched by index. With a `highlight`
/// that row is marked instead of `current`; `scroll` (last frame's offset and visible height)
/// scrolls the highlight into view. Returns the clicked item, the scroll offset and the height.
struct RowListOptions<'rows, 'text> {
    width: f32,
    current: &'text str,
    n: usize,
    row: &'rows dyn Fn(usize) -> Option<Row<'text>>,
    highlight: Option<usize>,
    scroll: Option<(f32, f32)>,
    preview: Option<&'rows dyn Fn(&mut Ui, &str) -> Response>,
    recent_rows: usize,
}

fn list_rows(ui: &mut Ui, options: RowListOptions<'_, '_>) -> (Option<String>, f32, f32) {
    let RowListOptions { width, current, n, row, highlight, scroll, preview, recent_rows } = options;
    let mut out = None;
    let row_h = if preview.is_some() { COMBO_PREVIEW_ROW_H } else { ui.spacing().interact_size.y };
    let desired_h = (n as f32 * (row_h + ui.spacing().item_spacing.y)).min(420.0);
    ui.set_min_height(desired_h);
    let mut area = egui::ScrollArea::vertical().max_height(desired_h);
    if let (Some(h), Some((offset, view_h))) = (highlight, scroll) {
        let top = h as f32 * (row_h + ui.spacing().item_spacing.y);
        let bottom = top + row_h;
        let offset = if view_h <= 0.0 {
            // No list was visible for the previous query. Start at the first row, including
            // its heading, rather than scrolling to the first selectable entry below it.
            0.0
        } else if top < offset {
            top
        } else if bottom > offset + view_h {
            bottom - view_h
        } else {
            offset
        };
        area = area.vertical_scroll_offset(offset.max(0.0));
    }
    let shown = area.show_rows(ui, row_h, n, |ui, range| {
        if let Some(v) = draw_rows(ui, RowDrawOptions { width, current, range, row, highlight, preview, row_height: row_h, recent_rows }) {
            out = Some(v);
        }
    });
    (out, shown.state.clamped_offset().y, shown.inner_rect.height())
}

/// How a drawn button looks this frame. Hover fades in over egui's animation time and the
/// pressed state blends in while the pointer is down, as on egui's own buttons. Framed buttons
/// take egui's widget visuals (fill, stroke, text colour, expansion) so they match `ui.button`;
/// frameless ones take the ribbon's hover/pressed tokens, like [`small`] and [`big`]. With
/// animation effects off (egui's animation time is zero) both states show at once.
pub struct DrawnState {
    pub fill: Color32,
    pub stroke: Stroke,
    pub text: Color32,
    pub expansion: f32,
}

pub fn drawn_state(ui: &Ui, resp: &Response, framed: bool) -> DrawnState {
    let pressed = resp.is_pointer_button_down_on();
    let h = ui.ctx().animate_bool_responsive(resp.id.with("hover"), resp.hovered() || pressed);
    let p = ui.ctx().animate_bool_with_time(resp.id.with("press"), pressed, ui.style().animation_time.min(0.06));
    if framed {
        let w = &ui.visuals().widgets;
        let mix = |a: Color32, b: Color32, c: Color32| a.lerp_to_gamma(b, h).lerp_to_gamma(c, p);
        let num = |a: f32, b: f32, c: f32| egui::lerp(egui::lerp(a..=b, h)..=c, p);
        DrawnState {
            fill: mix(w.inactive.weak_bg_fill, w.hovered.weak_bg_fill, w.active.weak_bg_fill),
            stroke: Stroke::new(
                num(w.inactive.bg_stroke.width, w.hovered.bg_stroke.width, w.active.bg_stroke.width),
                mix(w.inactive.bg_stroke.color, w.hovered.bg_stroke.color, w.active.bg_stroke.color),
            ),
            text: mix(w.inactive.fg_stroke.color, w.hovered.fg_stroke.color, w.active.fg_stroke.color),
            expansion: num(w.inactive.expansion, w.hovered.expansion, w.active.expansion),
        }
    } else {
        let t = Tokens::get(ui.ctx());
        DrawnState {
            fill: Color32::TRANSPARENT.lerp_to_gamma(t.hover, h).lerp_to_gamma(t.pressed, p),
            stroke: Stroke::NONE,
            text: t.text,
            expansion: 0.0,
        }
    }
}
