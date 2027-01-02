//! Thumbnails of the recent documents on File › Home and Open, from the shared
//! `nodalia_theme::thumbs`: the first page, drawn on a background thread, cached on disk by path,
//! size and time, and bounded. Files that cannot be read without asking (a password) or at all, and
//! the web build, keep the icon.

use std::path::Path;
use std::sync::Arc;

use letra_doc::Document;
use nodalia_theme::thumbs::{self, Thumbnail, Thumbs};

/// Documents larger than this keep the icon: the whole file is read to draw its first page.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Blocks laid out for the first page. Even one-line paragraphs in small type fill it well before.
const MAX_BLOCKS: usize = 160;

/// The stores behind the Recent lists and the large document on Home.
pub struct RecentThumbs {
    small: Thumbs,
    large: Thumbs,
}

impl Default for RecentThumbs {
    fn default() -> Self {
        // Tests keep their pictures in memory: they must not touch the person's cache.
        #[cfg(test)]
        return Self { small: Thumbs::in_dir(None, Arc::new(render)), large: Thumbs::large_in_dir(None, Arc::new(render_large)) };
        #[cfg(not(test))]
        Self { small: Thumbs::new("letra", Arc::new(render)), large: Thumbs::large("letra", Arc::new(render_large)) }
    }
}

impl RecentThumbs {
    /// The thumbnail of `path` (its texture and size) once it is drawn; the first call starts it.
    pub(crate) fn get(&mut self, ctx: &egui::Context, path: &str) -> Option<(egui::TextureId, egui::Vec2)> {
        self.small.get(ctx, path)
    }

    /// The same page, large and sharp: the last document on File › Home.
    pub(crate) fn large(&mut self, ctx: &egui::Context, path: &str) -> Option<(egui::TextureId, egui::Vec2)> {
        self.large.get(ctx, path)
    }

    pub(crate) fn set_enabled(&mut self, on: bool) {
        for store in [&mut self.small, &mut self.large] {
            if store.enabled() != on {
                store.set_enabled(on);
            }
        }
    }

    /// Empty the disk cache (File › Options › Advanced › Display).
    pub(crate) fn clear(&mut self) -> u64 {
        self.small.clear().saturating_add(self.large.clear())
    }

    /// The size of the disk cache, as text ("1.2 MB").
    pub(crate) fn cache_size(&self) -> String {
        crate::language_packs::size_text(self.small.cache_bytes().saturating_add(self.large.cache_bytes()))
    }
}

/// The first page at a thumbnail's size.
fn render(path: &Path) -> Option<Thumbnail> {
    // Twice the thumbnail's size, then averaged down, so small text turns into even grey lines.
    draw(path, thumbs::SIZE, 2.0)
}

/// The first page large enough to read.
fn render_large(path: &Path) -> Option<Thumbnail> {
    draw(path, thumbs::LARGE, 1.0)
}

/// Read a document and draw its first page, `side` pixels on its longer side, from a page drawn
/// `over` times that size.
fn draw(path: &Path, side: u32, over: f32) -> Option<Thumbnail> {
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let mut doc = letra_engine::io::open_path(path).ok()?;
    keep_start(&mut doc);
    let layout = letra_layout::layout(&doc, &mut letra_layout::LayoutCache::new(), &Default::default());
    let page = layout.pages.first()?;
    let longest = page.w.max(page.h);
    if !longest.is_finite() || longest <= 0.0 {
        return None;
    }
    let img = letra_render::render_page(&doc, page, over * side as f32 / longest, &Default::default());
    Thumbnail::fit_to(side, img.width, img.height, &img.to_straight())
}

/// Drop what the first page cannot show, so a long book is not laid out for one page. The first
/// section keeps its own page size when its break is in what goes.
fn keep_start(doc: &mut Document) {
    if doc.body.len() <= MAX_BLOCKS {
        return;
    }
    let section = doc.body.iter().skip(MAX_BLOCKS).find_map(|b| b.as_para().and_then(|p| p.section.as_deref().cloned()));
    doc.body.truncate(MAX_BLOCKS);
    if let Some(section) = section {
        doc.last_section = section;
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use letra_doc::{Paragraph, para_block};

    #[test]
    fn the_first_page_is_drawn_and_other_files_are_not() {
        let dir = std::env::temp_dir().join(format!("letra-recent-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("letter.docx");
        letra_engine::io::save_path(&path, &letra_engine::sample::sample_document()).unwrap();
        let drawn = render(&path).expect("a thumbnail");
        assert_eq!(drawn.width.max(drawn.height), thumbs::SIZE);
        assert!(drawn.height > drawn.width, "a portrait page");
        let ink = drawn.rgba.as_chunks::<4>().0.iter().filter(|p| p[0] < 200).count();
        assert!(ink > 200, "text and pictures, not a blank page: {ink}");

        let large = render_large(&path).expect("a large picture");
        assert_eq!(large.width.max(large.height), thumbs::LARGE);

        let junk = dir.join("junk.docx");
        std::fs::write(&junk, b"PK\x03\x04 not a document").unwrap();
        assert!(render(&junk).is_none());
        assert!(render(&dir.join("gone.docx")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_document_is_cut_to_its_start_and_keeps_its_first_page_size() {
        let mut doc = Document::new();
        doc.body = (0..1000).map(|_| para_block(Paragraph::default())).collect();
        let mut first = doc.last_section.clone();
        first.page_w = 300.0;
        doc.body[500] = para_block(Paragraph { section: Some(Box::new(first)), ..Default::default() });
        keep_start(&mut doc);
        assert_eq!((doc.body.len(), doc.last_section.page_w), (MAX_BLOCKS, 300.0));
    }
}
