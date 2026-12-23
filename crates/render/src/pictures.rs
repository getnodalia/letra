//! Opening big pictures away from the thread that paints: a scan or a photo can take most of a
//! second to decode, which a page being scrolled into view would wait for.

use std::sync::{Arc, Mutex};

use letra_doc::Document;
use letra_doc::picfx::PicFx;
use letra_geom::Rect;
use letra_layout::Page;
use letra_layout::display::{DisplayOptions, Draw, page_layers};

use crate::media::{lock, open_picture, opened};

/// A picture of fewer pixels opens within a frame: it is not worth drawing the page twice.
const SLOW_PIXELS: u64 = 1_500_000;

/// Pictures opened at a time: each may hold several copies of its pixels meanwhile.
const AT_ONCE: usize = 2;

/// A picture to open: its name, its bytes and how it is corrected.
type Job = (String, Arc<Vec<u8>>, PicFx);

#[derive(Default)]
struct Queue {
    waiting: std::collections::VecDeque<Job>,
    opening: Vec<Job>,
}

impl Queue {
    fn has(&self, job: &Job) -> bool {
        self.waiting.iter().chain(&self.opening).any(|j| same(j, job))
    }
}

fn same(a: &Job, b: &Job) -> bool {
    a.0 == b.0 && Arc::ptr_eq(&a.1, &b.1) && a.2 == b.2
}

fn queue() -> &'static Mutex<Queue> {
    static Q: std::sync::OnceLock<Mutex<Queue>> = std::sync::OnceLock::new();
    Q.get_or_init(Mutex::default)
}

/// Pictures being opened for a page, from [`open_pictures`].
pub struct Opening(Vec<Job>);

impl Opening {
    /// Are they all open?
    pub fn done(&self) -> bool {
        let q = lock(queue());
        !self.0.iter().any(|j| q.has(j))
    }
}

/// Starts opening the pictures of `page` (those in `area` of it, if given) that would hold up
/// drawing it. None when there are none, as on the web, which has no threads. `wake` is called as
/// each is ready.
pub fn open_pictures(
    doc: &Document,
    page: &Page,
    display: &DisplayOptions,
    area: Option<Rect>,
    wake: impl Fn() + Clone + Send + 'static,
) -> Option<Opening> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    let slow: Vec<Job> =
        pictures(doc, page, display, area).into_iter().filter(|(name, bytes, fx)| !opened(name, bytes, *fx) && is_slow(bytes)).collect();
    if slow.is_empty() {
        return None;
    }
    for job in &slow {
        let mut q = lock(queue());
        if q.has(job) {
            continue;
        }
        q.waiting.push_back(job.clone());
        if q.opening.len() < AT_ONCE {
            drop(q);
            let wake = wake.clone();
            if std::thread::Builder::new().name("pictures".into()).spawn(move || work(wake)).is_err() {
                // Without a thread, the page opens them as it is drawn.
                lock(queue()).waiting.clear();
                return None;
            }
        }
    }
    Some(Opening(slow))
}

/// Opens what is waiting, one picture after another.
fn work(wake: impl Fn()) {
    loop {
        let job = {
            let mut q = lock(queue());
            if q.opening.len() >= AT_ONCE {
                return;
            }
            let Some(job) = q.waiting.pop_front() else { return };
            q.opening.push(job.clone());
            job
        };
        // A decoder that panics on a broken file must not leave the page waiting for it.
        let opened = std::panic::catch_unwind(|| open_picture(&job.0, &job.1, job.2).is_some());
        if opened.is_err() {
            log::warn!("picture `{}` could not be opened", job.0);
        }
        lock(queue()).opening.retain(|j| !same(j, &job));
        wake();
    }
}

fn is_slow(bytes: &[u8]) -> bool {
    letra_geom::picture::dimensions(bytes).is_some_and(|(w, h)| u64::from(w) * u64::from(h) >= SLOW_PIXELS)
}

/// The pictures `page` draws, or those in `area` of it.
fn pictures(doc: &Document, page: &Page, display: &DisplayOptions, area: Option<Rect>) -> Vec<Job> {
    let mut out = Vec::new();
    for (_, layer) in &page_layers(doc, page, display) {
        collect(doc, layer, area, &mut out);
    }
    out
}

fn collect(doc: &Document, items: &[Draw], area: Option<Rect>, out: &mut Vec<Job>) {
    for it in items {
        match it {
            Draw::Image { rect, .. } if area.is_some_and(|a| !a.intersects(rect)) => {}
            Draw::Image { media, fx, .. } => {
                if let Some(bytes) = doc.media.get(media) {
                    out.push((media.clone(), bytes.clone(), fx.clamped()));
                }
            }
            Draw::Figure { draws: items, .. } | Draw::Clip { items, .. } => collect(doc, items, area, out),
            // Turned, they are not where their rectangles say.
            Draw::Turned { items, .. } | Draw::Rotated { items, .. } => collect(doc, items, None, out),
            _ => {}
        }
    }
}

/// Is this picture one to leave as a box for now (see [`crate::RenderOptions::defer_pictures`])?
pub(crate) fn deferred(doc: &Document, name: &str, fx: PicFx) -> bool {
    let Some(bytes) = doc.media.get(name) else { return false };
    let job = (name.to_string(), bytes.clone(), fx.clamped());
    lock(queue()).has(&job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RenderOptions, render_page};
    use letra_layout::{LayoutCache, LayoutOptions, Placed, layout};

    /// A page with a big picture is drawn at once with a box in its place, and with the picture
    /// once that is open.
    #[test]
    fn a_big_picture_opens_away_from_the_page() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(1600, 1200, image::Rgb([200, 30, 30])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let mut doc = Document::from_text("\u{FFFC}");
        let name = "opens-away.png";
        doc.media.insert(name.into(), Arc::new(png.into_inner()));
        let mut page = layout(&doc, &mut LayoutCache::new(), &LayoutOptions::default()).pages[0].clone();
        let rect = letra_geom::Rect::new(100.0, 100.0, 200.0, 150.0);
        page.items.push(Placed::Image {
            rect,
            media: name.into(),
            crop: [0.0; 4],
            story: Default::default(),
            path: Default::default(),
            off: 0,
            spin: Default::default(),
            fx: PicFx::default(),
        });
        let opts = RenderOptions { defer_pictures: true, ..Default::default() };
        let red = |r: &crate::Rendered| {
            let at = (175 * r.width as usize + 200) * 4;
            r.pixels[at] > 150 && r.pixels[at + 1] < 60
        };
        let (woken, ready) = std::sync::mpsc::channel();
        let away = letra_geom::Rect::new(0.0, 300.0, 600.0, 200.0);
        assert!(open_pictures(&doc, &page, &opts.display, Some(away), || {}).is_none(), "it is not in that part of the page");
        let opening = open_pictures(&doc, &page, &opts.display, Some(rect), move || {
            let _ = woken.send(());
        })
        .unwrap();
        ready.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        assert!(opening.done());
        assert!(open_pictures(&doc, &page, &opts.display, None, || {}).is_none(), "it is open");
        assert!(red(&render_page(&doc, &page, 1.0, &opts)));

        // While it opens, the page shows a box and doesn't wait.
        let other = "still-opening.png";
        let bytes = doc.media.get(name).map(|b| Arc::new(b.to_vec())).unwrap();
        doc.media.insert(other.into(), bytes.clone());
        if let Some(Placed::Image { media, .. }) = page.items.last_mut() {
            *media = other.into();
        }
        lock(queue()).opening.push((other.into(), bytes.clone(), PicFx::default().clamped()));
        assert!(!open_pictures(&doc, &page, &opts.display, None, || {}).unwrap().done());
        assert!(!red(&render_page(&doc, &page, 1.0, &opts)));
        assert!(!opened(other, &bytes, PicFx::default()), "drawing the page did not open it");
        // What is not the screen always has the picture.
        assert!(red(&render_page(&doc, &page, 1.0, &RenderOptions::default())));
        lock(queue()).opening.retain(|j| j.0 != other);
    }
}
