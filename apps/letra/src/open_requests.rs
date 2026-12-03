//! Documents the file manager asks the running Letra to open, and the macOS quit event.
//!
//! A Finder double-click, Open With, a drop on the Dock icon or `open -a Letra letter.docx` reach
//! macOS apps as a `kAEOpenDocuments` Apple event rather than as arguments, and on Linux and
//! Windows a second launch that only names files should open them in the window already running
//! instead of starting another. Both arrive through `nodalia-open` (nodalia-design), the one
//! mechanism every Nodalia app shares; its Objective-C interop is isolated in that crate, so this
//! workspace keeps `unsafe` forbidden.

use letra_ui_egui::WordApp;
use nodalia_open::{Inbox, Request};

/// Open the documents and act on the quit requests that arrived since the last frame. A document
/// opens like File › Open: beside the open ones, in place of an untouched blank one, or, when it
/// is already open, by showing it; a Word template starts a new document based on it, as Word's
/// default verb for one does (#3433). Quitting closes the window, which asks about every document
/// with unsaved changes.
pub fn poll(inbox: &Inbox, app: &mut WordApp, ctx: &egui::Context) {
    for e in inbox.drain() {
        match e {
            Request::Open(paths) => {
                for p in paths.iter().filter_map(|p| p.to_str()) {
                    match app.open_from_platform(p, None) {
                        // Leave Backstage, as opening from the Open dialog does.
                        Ok(_) => app.ui.backstage = false,
                        Err(e) => {
                            app.report_open_failure(p, &e);
                            // Backstage hides the status bar, so leave it to show the error.
                            app.ui.backstage = false;
                        }
                    }
                }
            }
            // Quitting asks about every document with unsaved changes, each in its window; the
            // app closes once that's done (`quit_requested`).
            Request::Quit => {
                app.quit();
                ctx.request_repaint();
            }
        }
    }
}
