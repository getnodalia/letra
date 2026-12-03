// SPDX-License-Identifier: MIT OR Apache-2.0
//! `academic.format`: set a whole document in the look a style guide asks for, in one step.
//!
//! A preset is a handful of numbers: the body face, size and leading, how paragraphs are told
//! apart, the page margins and what the three heading levels look like. They are written into the
//! document's styles (so every paragraph follows, and a later edit of a style still works) and
//! into its sections' margins, never into individual paragraphs, apart from the table cells that
//! must not take a first-line indent. The citation style that goes with the guide is set too.

use crate::{CmdError, CmdResult, Session, p};
use letra_doc::StoryRef;
use letra_doc::props::{Align, LineSpacing, TextColor};
use serde_json::{Value, json};
use std::sync::Arc;

/// One heading level of a preset.
struct Head {
    size: f32,
    bold: bool,
    italic: bool,
    caps: bool,
    align: Align,
    before: f32,
    after: f32,
    /// A chapter starts on a page of its own.
    page_break: bool,
}

/// Page margins, points.
struct Margins {
    top: f32,
    bottom: f32,
    left: f32,
    right: f32,
}

/// A style guide's page and text.
struct Preset {
    id: &'static str,
    font: &'static str,
    heading_font: &'static str,
    size: f32,
    /// Line spacing as a multiple of single.
    spacing: f32,
    align: Align,
    /// Space after a body paragraph, points.
    after: f32,
    /// First-line indent of body paragraphs, points (0 for none).
    indent: f32,
    margins: Margins,
    h1: Head,
    h2: Head,
    h3: Head,
    /// The citation style that goes with the guide.
    cite: Option<&'static str>,
    /// Headings in the accent colour of the Nodalia templates.
    accent: bool,
}

const CM: f32 = 28.346;
const IN: f32 = 72.0;

/// `face` is (bold, italic, capitals), `space` is (before, after) in points.
const fn head(size: f32, face: (bool, bool, bool), align: Align, space: (f32, f32), page_break: bool) -> Head {
    let (bold, italic, caps) = face;
    let (before, after) = space;
    Head { size, bold, italic, caps, align, before, after, page_break }
}

/// Every preset, in the order the pickers list them.
const PRESETS: [Preset; 4] = [
    // The classic Spanish final-project norm: Times 12 at 1.5, justified, 3 cm at the binding.
    Preset {
        id: "classic",
        font: "Times New Roman",
        heading_font: "Times New Roman",
        size: 12.0,
        spacing: 1.5,
        align: Align::Justify,
        after: 6.0,
        indent: 0.0,
        margins: Margins { top: 2.5 * CM, bottom: 2.5 * CM, left: 3.0 * CM, right: 2.5 * CM },
        h1: head(16.0, (true, false, true), Align::Left, (0.0, 18.0), true),
        h2: head(14.0, (true, false, false), Align::Left, (18.0, 8.0), false),
        h3: head(12.0, (true, true, false), Align::Left, (12.0, 6.0), false),
        cite: None,
        accent: false,
    },
    // APA 7: Times 12, double spaced, indented paragraphs, one inch all round.
    Preset {
        id: "apa7",
        font: "Times New Roman",
        heading_font: "Times New Roman",
        size: 12.0,
        spacing: 2.0,
        align: Align::Left,
        after: 0.0,
        indent: 0.5 * IN,
        margins: Margins { top: IN, bottom: IN, left: IN, right: IN },
        h1: head(12.0, (true, false, false), Align::Center, (0.0, 0.0), false),
        h2: head(12.0, (true, false, false), Align::Left, (0.0, 0.0), false),
        h3: head(12.0, (true, true, false), Align::Left, (0.0, 0.0), false),
        cite: Some("APA"),
        accent: false,
    },
    // IEEE: Times 10, single spaced and justified, narrow side margins.
    Preset {
        id: "ieee",
        font: "Times New Roman",
        heading_font: "Times New Roman",
        size: 10.0,
        spacing: 1.0,
        align: Align::Justify,
        after: 0.0,
        indent: 14.4,
        margins: Margins { top: 0.75 * IN, bottom: IN, left: 0.625 * IN, right: 0.625 * IN },
        h1: head(10.0, (false, false, true), Align::Center, (12.0, 6.0), false),
        h2: head(10.0, (false, true, false), Align::Left, (10.0, 4.0), false),
        h3: head(10.0, (false, true, false), Align::Left, (8.0, 3.0), false),
        cite: Some("IEEE"),
        accent: false,
    },
    // The look of Letra's own templates: a serif body with room between lines, sans headings.
    Preset {
        id: "modern",
        font: "Cambria",
        heading_font: "Calibri",
        size: 11.5,
        spacing: 1.3,
        align: Align::Justify,
        after: 6.9,
        indent: 0.0,
        margins: Margins { top: IN, bottom: IN, left: 85.0, right: IN },
        h1: head(22.0, (true, false, false), Align::Left, (0.0, 22.0), true),
        h2: head(15.0, (true, false, false), Align::Left, (16.5, 5.25), false),
        h3: head(12.5, (true, false, false), Align::Left, (11.25, 3.75), false),
        cite: None,
        accent: true,
    },
];

/// The ids of the presets.
pub fn preset_ids() -> Vec<&'static str> {
    PRESETS.iter().map(|p| p.id).collect()
}

fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id.eq_ignore_ascii_case(id.trim()))
}

/// The paragraph styles whose first line must stay flush left when body text is indented.
const FLUSH: [&str; 14] = [
    "Heading1",
    "Heading2",
    "Heading3",
    "Heading4",
    "Title",
    "Subtitle",
    "Caption",
    "TOCHeading",
    "TOC1",
    "TOC2",
    "TOC3",
    "FootnoteText",
    "Header",
    "Footer",
];

fn heading_style(s: &mut Session, n: u8, h: &Head, pre: &Preset, scale: f32) {
    let id = super::super::para::ensure_heading_style(s, n);
    let accent = pre.accent.then_some(TextColor::Rgb(crate::sample_design::ACCENT));
    if let Some(st) = Arc::make_mut(&mut s.doc.styles).get_mut(&id) {
        st.para.align = Some(h.align);
        st.para.space_before = Some(h.before);
        st.para.space_after = Some(h.after);
        st.para.keep_next = Some(true);
        st.para.keep_lines = Some(true);
        st.para.page_break_before = h.page_break.then_some(true);
        st.para.indent_first = Some(0.0);
        st.para.line_spacing = None;
        st.chr.font = Some(pre.heading_font.to_string());
        st.chr.size = Some(round_half(h.size * scale));
        st.chr.bold = Some(h.bold);
        st.chr.italic = Some(h.italic);
        st.chr.caps = h.caps.then_some(true);
        st.chr.color = Some(accent.unwrap_or(TextColor::Auto));
    }
}

fn round_half(x: f32) -> f32 {
    (x * 2.0).round() / 2.0
}

/// Set the title, subtitle, caption and note styles to suit `pre`, scaled with the body.
fn support_styles(s: &mut Session, pre: &Preset, size: f32) {
    let accent = pre.accent.then_some(TextColor::Rgb(crate::sample_design::ACCENT));
    let styles = Arc::make_mut(&mut s.doc.styles);
    if let Some(t) = styles.get_mut("Title") {
        t.para.align = Some(Align::Center);
        t.para.space_after = Some(12.0);
        t.chr.font = Some(pre.heading_font.to_string());
        t.chr.size = Some(round_half(size * 2.0));
        t.chr.bold = Some(true);
        t.chr.color = Some(accent.unwrap_or(TextColor::Auto));
    }
    if let Some(t) = styles.get_mut("Subtitle") {
        t.para.align = Some(Align::Center);
        t.chr.font = Some(pre.heading_font.to_string());
        t.chr.size = Some(round_half(size * 1.3));
        t.chr.italic = Some(false);
        t.chr.color = Some(TextColor::Auto);
    }
    if let Some(t) = styles.get_mut("Caption") {
        t.para.align = Some(Align::Left);
        t.para.line_spacing = Some(LineSpacing::Multiple(1.0));
        t.para.space_before = Some(6.0);
        t.para.space_after = Some(10.0);
        t.chr.size = Some(round_half((size - 1.5).max(8.0)));
        t.chr.italic = Some(false);
        t.chr.bold = Some(false);
    }
    if let Some(t) = styles.get_mut("FootnoteText") {
        t.para.line_spacing = Some(LineSpacing::Multiple(1.0));
        t.para.align = Some(Align::Left);
        t.chr.size = Some(round_half((size - 2.0).max(8.0)));
    }
}

/// `academic.format`: set the document in a preset's look.
pub(super) fn format(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "preset")?;
    let pre = preset(id).ok_or_else(|| CmdError::Params(format!("preset must be one of {:?}", preset_ids())))?;
    let size = match p::f32(v, "fontSize") {
        Some(x) if (6.0..=24.0).contains(&x) => x,
        Some(_) => return Err(CmdError::Params("fontSize must be between 6 and 24 points".into())),
        None => pre.size,
    };
    let spacing = match p::f32(v, "lineSpacing") {
        Some(x) if (0.8..=3.0).contains(&x) => x,
        Some(_) => return Err(CmdError::Params("lineSpacing must be between 0.8 and 3".into())),
        None => pre.spacing,
    };
    let align = match p::bool(v, "justify") {
        Some(true) => Align::Justify,
        Some(false) => Align::Left,
        None => pre.align,
    };
    let paper = match p::str(v, "paper").map(str::to_ascii_lowercase).as_deref() {
        None | Some("keep") => None,
        Some("a4") => Some((595.3, 841.9)),
        Some("letter") => Some((612.0, 792.0)),
        Some(o) => return Err(CmdError::Params(format!("paper must be a4, letter or keep, not {o:?}"))),
    };
    let scale = size / pre.size;

    {
        let styles = Arc::make_mut(&mut s.doc.styles);
        styles.default_chr.font = Some(pre.font.to_string());
        styles.default_chr.size = Some(size);
        styles.default_para.line_spacing = Some(LineSpacing::Multiple(spacing));
        styles.default_para.space_after = Some(round_half(pre.after * scale.max(0.5)));
        styles.default_para.align = Some(align);
        styles.default_para.widow_control = Some(true);
        // Normal carries the first-line indent; the styles that must stay flush say so.
        if let Some(n) = styles.get_mut("Normal") {
            n.para.indent_first = (pre.indent > 0.0).then_some(pre.indent);
        }
        for id in FLUSH {
            if let Some(st) = styles.get_mut(id) {
                st.para.indent_first = Some(0.0);
            }
        }
    }
    heading_style(s, 1, &pre.h1, pre, scale);
    heading_style(s, 2, &pre.h2, pre, scale);
    heading_style(s, 3, &pre.h3, pre, scale);
    support_styles(s, pre, size);

    // A justified long text reads better hyphenated; a ragged one needs none.
    s.doc.settings.auto_hyphenation = align == Align::Justify;
    if align == Align::Justify {
        s.doc.settings.consecutive_hyphen_limit = 3;
    }

    // Page: the margins of every section, and the paper when asked.
    let ends: Vec<usize> = s.doc.sections().iter().map(|(e, _)| *e).collect();
    for end in ends {
        let sp = s.doc.section_mut(end);
        if let Some((w, h)) = paper {
            let (w, h) = if sp.landscape { (h, w) } else { (w, h) };
            sp.page_w = w;
            sp.page_h = h;
        }
        sp.margin_top = pre.margins.top;
        sp.margin_bottom = pre.margins.bottom;
        sp.margin_left = pre.margins.left;
        sp.margin_right = pre.margins.right;
        sp.gutter = 0.0;
    }

    // Table cells keep their text flush left whatever the body's indent.
    if pre.indent > 0.0 {
        flush_table_cells(s)?;
    }

    // Numbered headings (1, 1.1, 1.1.1), when asked.
    let mut numbered = None;
    if let Some(on) = p::bool(v, "numbering") {
        numbered = Some(on);
        super::super::lists::number_headings(s, on)?;
    }

    // The citation style of the guide.
    let mut cite = None;
    if p::bool(v, "citationStyle").unwrap_or(true)
        && let Some(name) = pre.cite
        && let Some(st) = super::super::citations::find_style(name)
    {
        s.bib_style = st.name.to_string();
        s.doc.settings.bib_style = Some(st.name.to_string());
        super::super::citations::update_citations(s)?;
        cite = Some(st.name);
    }
    super::super::para::touch_all(s);
    Ok(json!({
        "preset": pre.id,
        "font": pre.font,
        "size": size,
        "lineSpacing": spacing,
        "justified": align == Align::Justify,
        "margins": {"top": pre.margins.top, "bottom": pre.margins.bottom, "left": pre.margins.left, "right": pre.margins.right},
        "numbering": numbered,
        "citationStyle": cite,
    }))
}

/// A paragraph in a table cell with no style of its own gets an explicit zero first-line indent.
fn flush_table_cells(s: &mut Session) -> Result<(), CmdError> {
    for path in s.doc.para_paths(StoryRef::Body) {
        if path.cell().is_none() {
            continue;
        }
        let Some(para) = s.doc.para(StoryRef::Body, &path) else { continue };
        if para.props.style.as_deref().is_none_or(|id| id == "Normal") && para.props.indent_first.is_none() {
            let para = s.doc.para_mut(StoryRef::Body, &path)?;
            para.props.indent_first = Some(0.0);
            para.touch();
        }
    }
    Ok(())
}
