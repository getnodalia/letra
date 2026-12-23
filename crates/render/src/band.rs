//! Redrawing a page after an edit: typing changes a few lines of the page on screen, so only the
//! band of rows those lines are in is drawn again.

use std::fmt::Write as _;
use std::hash::{Hash, Hasher};

use letra_doc::Document;
use letra_doc::props::Rgb;
use letra_layout::Page;
use letra_layout::display::{Draw, page_layers};

use crate::{MAX_SIDE, RenderOptions, Rendered, kurbo::Affine, page_size, render_layers};

/// What a page's raster shows, item by item in drawing order, to tell what an edit changed.
#[derive(Clone, Debug, Default)]
pub struct PageInk {
    items: Vec<Mark>,
}

/// One item: a fingerprint of how it draws and the rows (page points) it may reach.
#[derive(Clone, Copy, Debug)]
struct Mark {
    key: u64,
    top: f32,
    bottom: f32,
}

/// How to bring a page's raster up to date.
pub enum Redraw {
    /// The raster of the whole page.
    Page(Rendered),
    /// The rows from `top` (pixels) down that changed; the others are as they were.
    Band { top: u32, rows: Rendered },
    /// The page looks as it did.
    Nothing,
}

/// Rows are taken in blocks of this many pixels, so a band is rasterised on the same grid as the
/// whole page is.
const BLOCK: u32 = 16;

/// Draws `page` at `scale` pixels per point again. `before` is what the raster to bring up to date
/// shows; another page size, `scale`, background or `opts`, and it is drawn whole. Also returns what the page shows now.
pub fn render_page_again(doc: &Document, page: &Page, scale: f32, opts: &RenderOptions, before: Option<&PageInk>) -> (Redraw, PageInk) {
    let layers = page_layers(doc, page, &opts.display);
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let ink = PageInk::of(doc, page, scale, opts, &layers);
    let (w, h) = page_size(page, scale);
    let whole = || Redraw::Page(render_layers(doc, page, (w, h), Affine::scale(scale as f64), opts, &layers, letra_geom::MAX_RASTER_PIXELS));
    // Over the pixel cap the page is drawn smaller than asked: its rows are not `scale` apart.
    let capped = letra_geom::fit_pixels(w, h, letra_geom::MAX_RASTER_PIXELS) != (w, h);
    let Some(before) = before.filter(|_| !capped) else { return (whole(), ink) };
    let Some((top, bottom)) = before.changed(&ink) else { return (Redraw::Nothing, ink) };
    let first = ((top * scale - 2.0).clamp(0.0, MAX_SIDE as f32) as u32).min(h) / BLOCK * BLOCK;
    let last = (((bottom * scale + 2.0).clamp(0.0, MAX_SIDE as f32)).ceil() as u32).next_multiple_of(BLOCK).min(h);
    let rows = last.saturating_sub(first);
    if rows == 0 {
        return (Redraw::Nothing, ink);
    }
    if u64::from(rows) * 4 > u64::from(h) * 3 {
        return (whole(), ink);
    }
    let view = Affine::translate((0.0, -f64::from(first))) * Affine::scale(scale as f64);
    let rows = render_layers(doc, page, (w, rows), view, opts, &layers, letra_geom::MAX_RASTER_PIXELS);
    (Redraw::Band { top: first, rows }, ink)
}

impl PageInk {
    fn of(doc: &Document, page: &Page, scale: f32, opts: &RenderOptions, layers: &[(f32, Vec<Draw>)]) -> PageInk {
        let mut items = Vec::with_capacity(1 + layers.iter().map(|(_, l)| l.len() + 1).sum::<usize>());
        // What every row shows: the paper with what is on it, and how items are drawn.
        let mut under = std::collections::hash_map::DefaultHasher::new();
        [page.w, page.h, scale].map(f32::to_bits).hash(&mut under);
        // What `opts.display` changes is in the items.
        let RenderOptions { display: _, paper: _, mark_color, text_darkening, hinting, dark, dark_paper, read_paper, defer_pictures: _ } = opts;
        (rgb(opts.paper_of(doc)), rgb(*mark_color), text_darkening, hinting, dark, dark_paper, read_paper.map(rgb)).hash(&mut under);
        debug(&(&doc.settings.watermark, &doc.settings.page_picture), &mut under);
        // Items name their pictures: one whose bytes changed draws differently under its old name.
        for (name, bytes) in &doc.media {
            (name, std::sync::Arc::as_ptr(bytes) as usize, bytes.len()).hash(&mut under);
        }
        items.push(Mark { key: under.finish(), top: f32::NEG_INFINITY, bottom: f32::INFINITY });
        for (alpha, layer) in layers {
            // Fading applies to a layer whole: with another opacity every row changes.
            items.push(Mark { key: u64::from(alpha.to_bits()), top: f32::NEG_INFINITY, bottom: f32::INFINITY });
            items.extend(layer.iter().map(Mark::of));
        }
        PageInk { items }
    }

    /// The rows (page points) where a page showing `self` and one showing `now` may differ.
    fn changed(&self, now: &PageInk) -> Option<(f32, f32)> {
        let (a, b) = (&self.items, &now.items);
        let same = |(x, y): &(&Mark, &Mark)| x.key == y.key;
        let head = a.iter().zip(b).take_while(same).count();
        let tail = a.iter().skip(head).rev().zip(b.iter().skip(head).rev()).take_while(same).count();
        let middle = |v: &[Mark]| v.get(head..v.len() - tail).unwrap_or_default().to_vec();
        middle(a).into_iter().chain(middle(b)).map(|m| (m.top, m.bottom)).reduce(|x, y| (x.0.min(y.0), x.1.max(y.1)))
    }
}

impl Mark {
    fn of(it: &Draw) -> Mark {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let (top, bottom) = match it {
            Draw::Glyphs { face, size, glyphs, color, alpha, synth_bold, synth_italic, text_bg, x_scale, text: _, link: _, ranges: _ } => {
                (0u8, std::ptr::from_ref(face.get()) as usize, size.to_bits(), alpha.to_bits(), synth_bold, synth_italic, x_scale.to_bits())
                    .hash(&mut h);
                rgb(*color).hash(&mut h);
                text_bg.map(rgb).hash(&mut h);
                let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
                for (g, x, y) in glyphs {
                    (g, x.to_bits(), y.to_bits()).hash(&mut h);
                    (top, bottom) = (top.min(*y), bottom.max(*y));
                }
                // Letters with stacked marks and swashes reach well past the font's own height.
                (top - 3.0 * size, bottom + 2.0 * size)
            }
            Draw::Fill { rect, color, alpha, text_bg } => {
                (1u8, bits(rect), rgb(*color), alpha.to_bits(), text_bg).hash(&mut h);
                (rect.y, rect.bottom())
            }
            Draw::Line { x0, y0, x1, y1, width, .. } => {
                (2u8, x0.to_bits(), y0.to_bits(), x1.to_bits(), y1.to_bits()).hash(&mut h);
                debug(it, &mut h);
                let reach = 3.0 * width + 2.0;
                (y0.min(*y1) - reach, y0.max(*y1) + reach)
            }
            Draw::Mark { baseline, size, .. } | Draw::MarkText { baseline, size, .. } => {
                debug(it, &mut h);
                (baseline - 3.0 * size, baseline + 2.0 * size)
            }
            Draw::Image { rect, .. } | Draw::Clip { rect, .. } => {
                debug(it, &mut h);
                (rect.y, rect.bottom())
            }
            // Turned, with effects or of any outline: if one changes, the page is drawn whole.
            Draw::Shape { .. }
            | Draw::Ink { .. }
            | Draw::Path { .. }
            | Draw::Figure { .. }
            | Draw::Turned { .. }
            | Draw::Rotated { .. }
            | Draw::Art { .. } => {
                debug(it, &mut h);
                (f32::NEG_INFINITY, f32::INFINITY)
            }
        };
        let sound = top.is_finite() && bottom.is_finite();
        Mark { key: h.finish(), top: if sound { top } else { f32::NEG_INFINITY }, bottom: if sound { bottom } else { f32::INFINITY } }
    }
}

fn rgb(c: Rgb) -> (u8, u8, u8) {
    (c.0, c.1, c.2)
}

fn bits(r: &letra_geom::Rect) -> [u32; 4] {
    [r.x, r.y, r.w, r.h].map(f32::to_bits)
}

/// Hashes everything an item says about itself, without building the text.
fn debug(it: &impl std::fmt::Debug, h: &mut impl Hasher) {
    struct Into<'a, H>(&'a mut H);
    impl<H: Hasher> std::fmt::Write for Into<'_, H> {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    // Writing into a hasher cannot fail.
    let _ = write!(Into(h), "{it:?}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use letra_layout::{LayoutCache, LayoutOptions, layout};

    const TEXT: [&str; 6] = [
        "Every Thursday evening the old print shop fills with people who make things.",
        "Painters set up by the north windows, where the light stays longest.",
        "The typesetters keep to the back room; Ångström, façade and Ǻ need tall letters.",
        "Someone always brings bread.",
        "By nine the presses are warm and the first proofs hang on the line.",
        "Nobody signs them.",
    ];

    fn page(lines: &[&str]) -> (Document, Page) {
        let doc = Document::from_text(&lines.join("\n"));
        let l = layout(&doc, &mut LayoutCache::new(), &LayoutOptions::default());
        (doc, l.pages[0].clone())
    }

    /// Editing a line redraws only the rows around it, and the raster is the one a whole page
    /// drawn anew gives, hinted or not and at any scale.
    #[test]
    fn an_edited_line_redraws_its_rows_only() {
        let (doc, before) = page(&TEXT);
        let mut lines = TEXT;
        lines[2] = "The typesetters keep to the back room, and Ångström stays.";
        let (edited, after) = page(&lines);
        for scale in [1.0, 1.37, 2.0] {
            for hinting in [false, true] {
                let opts = RenderOptions { hinting, ..Default::default() };
                let (Redraw::Page(mut raster), ink) = render_page_again(&doc, &before, scale, &opts, None) else { panic!("a first raster is whole") };
                let (Redraw::Band { top, rows }, now) = render_page_again(&edited, &after, scale, &opts, Some(&ink)) else {
                    panic!("one line changed")
                };
                assert_eq!(rows.width, raster.width);
                assert!(rows.height * 4 < raster.height, "{} of {} rows", rows.height, raster.height);
                let at = (top * raster.width * 4) as usize;
                raster.pixels[at..at + rows.pixels.len()].copy_from_slice(&rows.pixels);
                let whole = crate::render_page(&edited, &after, scale, &opts);
                let off = raster.pixels.iter().zip(&whole.pixels).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(off <= Some(2), "scale {scale}, hinting {hinting}: off by {off:?}");
                assert!(matches!(render_page_again(&edited, &after, scale, &opts, Some(&now)).0, Redraw::Nothing));
            }
        }
    }

    /// Lines added above the others move them all: every row they were or are in is redrawn.
    #[test]
    fn moved_lines_are_redrawn_where_they_were_and_are() {
        let (_, before) = page(&TEXT);
        let (doc, after) = page(&[&["New first line."], &TEXT[..]].concat());
        let opts = RenderOptions::default();
        let (_, was) = render_page_again(&doc, &before, 1.0, &opts, None);
        let is = PageInk::of(&doc, &after, 1.0, &opts, &page_layers(&doc, &after, &opts.display));
        let (top, bottom) = was.changed(&is).unwrap();
        let body = before.body;
        assert!(top <= body.y + 12.0 && bottom >= body.y + 6.0 * 14.0, "{top}..{bottom} in {body:?}");
        assert!(was.changed(&was).is_none());
    }

    /// Another zoom, theme or watermark changes every row.
    #[test]
    fn a_page_drawn_another_way_is_drawn_whole() {
        let (mut doc, p) = page(&TEXT);
        let opts = RenderOptions::default();
        let (_, was) = render_page_again(&doc, &p, 1.0, &opts, None);
        let whole = |r: (Redraw, PageInk)| matches!(r.0, Redraw::Page(_));
        assert!(whole(render_page_again(&doc, &p, 1.5, &opts, Some(&was))));
        assert!(whole(render_page_again(&doc, &p, 1.0, &RenderOptions { dark: true, ..opts.clone() }, Some(&was))));
        assert!(whole(render_page_again(&doc, &p, 1.0, &RenderOptions { hinting: !opts.hinting, ..opts.clone() }, Some(&was))));
        doc.settings.watermark = Some(letra_doc::Watermark::default());
        assert!(whole(render_page_again(&doc, &p, 1.0, &opts, Some(&was))));
    }

    /// A picture whose bytes change under the same name redraws the page.
    #[test]
    fn a_changed_picture_redraws_the_page() {
        let (mut doc, p) = page(&TEXT);
        let opts = RenderOptions::default();
        doc.media.insert("a.png".into(), std::sync::Arc::new(vec![1]));
        let (_, was) = render_page_again(&doc, &p, 1.0, &opts, None);
        doc.media.insert("a.png".into(), std::sync::Arc::new(vec![2]));
        assert!(matches!(render_page_again(&doc, &p, 1.0, &opts, Some(&was)).0, Redraw::Page(_)));
    }
}
