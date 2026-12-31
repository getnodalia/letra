//! The files Letra opens are the files its installers say it opens: the Windows registrations name
//! the extensions, the desktop entry the MIME types they stand for, and each of them really opens.
//! (The macOS document types are system UTIs, which carry no extension to compare.)

use std::path::Path;

use letra_doc::StoryRef;
use letra_engine::io::{OPEN_EXTS, open_bytes, save_bytes};

/// What a double-click in the file manager is meant to open: the extension and the MIME type
/// the desktop entry declares for it. Plain text is an "Open with" candidate on Windows only: the
/// Linux entry leaves `text/plain` to the desktop's text editor.
const ASSOCIATED: &[(&str, &str)] = &[
    ("let", "application/x-letra"),
    ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
    ("docm", "application/vnd.ms-word.document.macroEnabled.12"),
    ("dotx", "application/vnd.openxmlformats-officedocument.wordprocessingml.template"),
    ("dotm", "application/vnd.ms-word.template.macroEnabled.12"),
    ("doc", "application/msword"),
    ("dot", "application/msword-template"),
    ("rtf", "application/rtf"),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("md", "text/markdown"),
    ("txt", ""),
];

fn packaging(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging").join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

#[test]
fn every_associated_extension_is_one_letra_opens() {
    for (ext, _) in ASSOCIATED {
        assert!(OPEN_EXTS.contains(ext), ".{ext}");
    }
}

#[test]
fn the_windows_installer_registers_every_associated_extension() {
    let wix = packaging("windows/letra.wxs");
    for (ext, _) in ASSOCIATED {
        assert!(wix.contains(&format!("Software\\Classes\\.{ext}\\OpenWithProgids")), "letra.wxs: .{ext}");
    }
}

#[test]
fn the_desktop_entry_lists_the_mime_type_of_every_associated_extension() {
    let desktop = packaging("linux/dev.danielmiguelt.Letra.desktop");
    let line = desktop.lines().find_map(|l| l.strip_prefix("MimeType=")).expect("MimeType=");
    for (ext, mime) in ASSOCIATED.iter().filter(|(_, mime)| !mime.is_empty()) {
        assert!(line.split(';').any(|m| m == *mime), ".{ext}: {mime}");
    }
}

#[test]
fn every_associated_format_letra_writes_opens_again_with_its_text() {
    let seed = open_bytes("seed.txt", b"Hello Letra").unwrap();
    for (ext, _) in ASSOCIATED {
        // Word 97-2003 files are read, never written.
        if matches!(*ext, "doc" | "dot") {
            continue;
        }
        let name = format!("book.{ext}");
        let bytes = save_bytes(&name, &seed).unwrap_or_else(|e| panic!(".{ext}: {e}"));
        let doc = open_bytes(&name, &bytes).unwrap_or_else(|e| panic!(".{ext}: {e}"));
        assert!(doc.plain_text(StoryRef::Body).contains("Hello Letra"), ".{ext}");
    }
}

#[test]
fn word_97_files_open_under_both_their_extensions() {
    let bytes = crate::date_fields::binary_doc_with_stale_date();
    for name in ["old.doc", "old.dot"] {
        let doc = open_bytes(name, &bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!doc.plain_text(StoryRef::Body).trim().is_empty(), "{name}");
    }
}
