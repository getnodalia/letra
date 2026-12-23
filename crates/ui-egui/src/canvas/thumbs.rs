//! The small page pictures of the Navigation pane's Pages tab.

use std::collections::HashMap;
use std::sync::Arc;

use letra_layout::DocLayout;

use super::{PageKeys, page_doc, page_image, page_render_options, view_key};
use crate::WordApp;

/// Pictures kept outside the pages last asked for, so scrolling back a little finds them ready.
const KEEP: usize = 24;
/// The tallest a picture is for its width: Web Layout's one endless page shows its top.
const TALLEST: f32 = 1.6;

/// Small page rasters by page, each with what it was drawn from.
#[derive(Default)]
pub(crate) struct PageThumbs {
    shown: HashMap<usize, (u64, egui::TextureHandle)>,
    keys: PageKeys,
    /// The frame that drew the last one: at most one a frame, so a long document stays smooth.
    drawn_in: Option<u64>,
}

/// The size of page `i`'s picture, `width` wide.
pub(crate) fn thumb_size(layout: &DocLayout, i: usize, width: f32) -> egui::Vec2 {
    let ratio = layout.pages.get(i).map_or(1.0, |p| p.h / p.w.max(1.0));
    egui::vec2(width, width * if ratio.is_finite() { ratio.clamp(0.2, TALLEST) } else { 1.0 })
}

/// Page `i` drawn `width` points wide, or the last one drawn while the new one waits its turn.
/// `None` until the first is ready; a repaint is asked for then.
pub(crate) fn page_thumb(app: &mut WordApp, ctx: &egui::Context, layout: &Arc<DocLayout>, i: usize, width: f32) -> Option<egui::TextureId> {
    use std::hash::{Hash, Hasher};
    let page = layout.pages.get(i)?;
    let size = thumb_size(layout, i, width);
    let scale = (width * ctx.pixels_per_point() / page.w.max(1.0)).clamp(0.01, 2.0);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (view_key(app, false, None, true), scale.to_bits(), app.canvas.thumbs.keys.content(layout, i)).hash(&mut h);
    let key = h.finish();
    if let Some((k, tex)) = app.canvas.thumbs.shown.get(&i)
        && *k == key
    {
        return Some(tex.id());
    }
    let frame = ctx.cumulative_frame_nr();
    if app.canvas.thumbs.drawn_in == Some(frame) {
        ctx.request_repaint();
        return app.canvas.thumbs.shown.get(&i).map(|(_, tex)| tex.id());
    }
    let area = letra_geom::Rect::new(0.0, 0.0, page.w, (size.y / width.max(1.0) * page.w).min(page.h));
    let image = page_image(&letra_render::render_area(page_doc(app), page, area, scale, &page_render_options(app, false)));
    let tex = ctx.load_texture(format!("page{i}-thumb"), image, egui::TextureOptions::LINEAR);
    let thumbs = &mut app.canvas.thumbs;
    thumbs.drawn_in = Some(frame);
    let pages = layout.pages.len();
    thumbs.shown.retain(|k, _| *k < pages && k.abs_diff(i) <= KEEP);
    let id = tex.id();
    thumbs.shown.insert(i, (key, tex));
    Some(id)
}
