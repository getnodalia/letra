// SPDX-License-Identifier: MIT OR Apache-2.0
//! The assistant's tools for making a document that is finished and well designed:
//! `build_document` writes a whole document (cover, title, headings, paragraphs with **bold** and
//! *italic*, lists, tables, quotes, callouts, a table of contents, page numbers) in one call;
//! `set_design` chooses the look (theme, fonts, accent, spacing); `style_blocks` restyles what is
//! already there; `run_commands` is a batch; `review_document` is the check of how it came out.
//!
//! Everything here goes through the command registry, like a person on the ribbon would. One tool
//! call is one undo step, and a call that fails leaves the document as it was
//! (`LetraHost::call`).

use nodalia_assistant::ToolSpec;
use serde_json::{Value, json};

use super::{LetraHost, clip, forbidden, object, str_arg, text, tool};

/// Most blocks one `build_document` call writes, and the items in one list.
const MAX_BLOCKS: usize = 400;
const MAX_ITEMS: usize = 200;
/// The engine's own table limits (`insert.spreadsheet`), checked before any padding.
const MAX_TABLE_ROWS: usize = 1000;
const MAX_TABLE_COLS: usize = 63;
/// Most commands one `run_commands` call runs.
const MAX_BATCH: usize = 60;
/// Findings the automatic check hands back in one message.
const REVIEW_LINES: usize = 12;
/// The accent a table takes when the call and the theme give none.
const FALLBACK_ACCENT: &str = "1F4E79";
/// Padding inside the cells of a built table, points.
const CELL_PAD_Y: f64 = 4.0;
const CELL_PAD_X: f64 = 8.0;

/// The tools this file adds to the host's list.
pub(super) fn tools() -> Vec<ToolSpec> {
    let block = json!({
        "type": "object",
        "description": "One block. `type` is one of: cover, title, subtitle, heading, paragraph, bullets, numbered, quote, callout, table, caption, divider, pageBreak, toc.",
        "properties": {
            "type": text("The kind of block"),
            "text": text("The text. In paragraph, quote, callout, heading and caption, **bold** and *italic* work inside it."),
            "level": json!({"type": "integer", "minimum": 1, "maximum": 4, "description": "heading: 1 to 4"}),
            "title": text("cover: the title; callout: a bold first line; toc: the heading above it"),
            "subtitle": text("cover: the line under the title"),
            "author": text("cover: who it is by"),
            "items": json!({"type": "array", "items": {"type": "string"}, "description": "bullets and numbered: one string per item (bold and italic work)"}),
            "by": text("quote: who said it"),
            "values": json!({"type": "array", "description": "table: rows of cells, all the same length", "items": {"type": "array", "items": {"type": ["string", "number", "boolean", "null"]}}}),
            "header": json!({"type": "boolean", "description": "table: the first row is a header row (default true)"}),
            "totalRow": json!({"type": "boolean", "description": "table: the last row is a total row, set in bold"}),
            "align": json!({"description": "paragraph and quote: left, center, right or justify. table: one entry per column (numbers right-aligned by default)"}),
            "widths": json!({"type": "array", "items": {"type": "number"}, "description": "table: column widths in points (the table fits the page width when omitted)"}),
            "accent": text("table and callout: a colour RRGGBB (default: the theme's heading colour)"),
            "size": json!({"type": "number", "description": "paragraph: font size in points, for a lead or a note"}),
            "color": text("paragraph: text colour RRGGBB"),
            "spaceAfter": json!({"type": "number", "description": "paragraph: space after in points"}),
            "levels": json!({"type": "integer", "minimum": 1, "maximum": 4, "description": "toc: how many heading levels (default 3)"}),
        },
        "required": ["type"],
    });
    vec![
        tool(
            "build_document",
            "Write a document in one call: the blocks in order, formatted with the document's styles, so it comes out finished: real Title and Heading styles, lists, styled tables with a shaded header, callouts, a table of contents and page numbers. It appends at the end of the document (or starts over with replace=true). Prefer it to typing paragraphs one by one. Choose the look with the `design` argument or set_design first. Check the result with review_document.",
            object(
                json!({
                    "blocks": json!({"type": "array", "items": block, "description": format!("The blocks, at most {MAX_BLOCKS}")}),
                    "replace": json!({"type": "boolean", "description": "Start over: the existing body is removed first"}),
                    "design": design_schema(),
                    "page": json!({"type": "object", "properties": {
                        "margins": text("normal, narrow, moderate or wide"),
                        "orientation": text("portrait or landscape"),
                    }}),
                    "header": text("Text for the page header (a short title or the company)"),
                    "footer": text("Text for the page footer"),
                    "pageNumbers": json!({"type": "boolean", "description": "Put page numbers in the footer"}),
                }),
                &["blocks"],
            ),
            false,
        ),
        tool(
            "set_design",
            "Choose the document's look: a theme (fonts and colours), a style set (how Title and headings are drawn), paragraph spacing, an accent colour for headings, fonts, body size, line spacing, page colour. It changes the styles, so everything already written follows.",
            design_schema(),
            false,
        ),
        tool(
            "style_blocks",
            "Restyle paragraphs that already exist, by block index (from the snapshot): apply a style, alignment, spacing, size, colour, bold or italic, a list. Use it to fix a document's look without retyping it.",
            object(
                json!({
                    "from": json!({"type": "integer", "minimum": 0, "description": "First block"}),
                    "to": json!({"type": "integer", "minimum": 0, "description": "Last block (default: the same as from)"}),
                    "style": text("A style name: Title, Subtitle, Heading 1 to 4, Normal, Quote, Intense Quote, Caption, List Paragraph"),
                    "align": text("left, center, right or justify"),
                    "spaceBefore": json!({"type": "number"}),
                    "spaceAfter": json!({"type": "number"}),
                    "lineSpacing": json!({"type": "number", "description": "A multiple: 1, 1.15, 1.5"}),
                    "size": json!({"type": "number"}),
                    "color": text("RRGGBB"),
                    "bold": json!({"type": "boolean"}),
                    "italic": json!({"type": "boolean"}),
                    "list": text("bullets, numbered or none"),
                }),
                &["from"],
            ),
            false,
        ),
        tool(
            "run_commands",
            &format!(
                "Run several Letra commands in one step, in order, on the current selection: each item is {{command, params}}. At most {MAX_BATCH}. All of them are one undo step; if one fails none of them happens. Find commands with list_commands."
            ),
            object(
                json!({"commands": json!({"type": "array", "items": object(json!({"command": text("Command id"), "params": json!({"type": "object"})}), &["command"])})}),
                &["commands"],
            ),
            false,
        ),
        tool(
            "review_document",
            "Check how the document looks and read the findings: fake headings made with Bold, empty paragraphs used as spacing, skipped heading levels, fonts that disagree, tables with no header row, walls of text, no page numbers. Run it after building or editing and fix what it names.",
            object(json!({}), &[]),
            true,
        ),
    ]
}

fn design_schema() -> Value {
    object(
        json!({
            "theme": text("Craft (blue, clean), Studio (serif, burgundy), Gallery (grotesque, black and red), Atelier (serif, plum), Darkroom (geometric, teal), Sketchbook (humanist, green)"),
            "styleSet": text("default, basic, lines, shaded, casual, centered, minimalist or title"),
            "spacing": text("default, none, compact, tight, open, relaxed or double"),
            "accent": text("Colour RRGGBB for Title and the headings"),
            "headingFont": text("A font family for the headings"),
            "bodyFont": text("A font family for the body"),
            "bodySize": json!({"type": "number", "description": "Body size in points (10 to 12 reads well)"}),
            "lineSpacing": json!({"type": "number", "description": "Body line spacing as a multiple (1.15 to 1.5)"}),
            "pageColor": text("Page colour RRGGBB, or none"),
        }),
        &[],
    )
}

/// What the model's `design` or `set_design` input holds that Letra can use.
fn hex(v: &Value, key: &str) -> Option<String> {
    let s = v.get(key)?.as_str()?.trim().trim_start_matches('#');
    (s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| s.to_uppercase())
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite())
}

/// A paragraph the way the builder will write it: its style and the direct touches.
#[derive(Default)]
struct Para<'a> {
    style: &'a str,
    align: Option<&'a str>,
    size: Option<f64>,
    color: Option<String>,
    bold: bool,
    italic: bool,
    space_after: Option<f64>,
    space_before: Option<f64>,
    props: Option<Value>,
}

/// One piece of a paragraph's text with the emphasis it carries.
struct Seg {
    text: String,
    bold: bool,
    italic: bool,
}

/// Splits `**bold**` and `*italic*` (or `_italic_`) out of `s`. Unbalanced markers stay text.
fn segments(s: &str) -> Vec<Seg> {
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<Seg> = Vec::new();
    let (mut bold, mut italic) = (false, false);
    let mut cur = String::new();
    let mut i = 0;
    let push = |out: &mut Vec<Seg>, cur: &mut String, bold: bool, italic: bool| {
        if !cur.is_empty() {
            out.push(Seg { text: std::mem::take(cur), bold, italic });
        }
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '*' && chars.get(i + 1) == Some(&'*') {
            let closes = bold || chars[i + 2..].windows(2).any(|w| w == ['*', '*']);
            if closes {
                push(&mut out, &mut cur, bold, italic);
                bold = !bold;
                i += 2;
                continue;
            }
        }
        if (c == '*' || c == '_') && !chars.get(i + 1).is_some_and(|n| n.is_whitespace()) || (c == '*' && italic) {
            let closes = italic || chars[i + 1..].contains(&c);
            let word_inner = c == '_' && i > 0 && chars[i - 1].is_alphanumeric() && !italic;
            if closes && !word_inner {
                push(&mut out, &mut cur, bold, italic);
                italic = !italic;
                i += 1;
                continue;
            }
        }
        cur.push(c);
        i += 1;
    }
    push(&mut out, &mut cur, bold, italic);
    if out.is_empty() {
        out.push(Seg { text: String::new(), bold: false, italic: false });
    }
    out
}

/// Whether every cell of column `col` below the header reads as a number.
fn numeric_column(rows: &[Vec<String>], col: usize, header: bool) -> bool {
    let body = rows.iter().skip(usize::from(header));
    let mut any = false;
    for r in body {
        let cell = r.get(col).map_or("", |c| c.trim());
        if cell.is_empty() {
            continue;
        }
        let t: String = cell.chars().filter(|c| !matches!(c, ',' | ' ' | '%' | '€' | '$' | '£' | '+' | '(' | ')')).collect();
        if t.parse::<f64>().is_err() {
            return false;
        }
        any = true;
    }
    any
}

fn cell_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

impl LetraHost<'_> {
    fn cmd(&mut self, id: &str, params: Value) -> Result<Value, String> {
        self.app.session.close_typing();
        self.app.execute(id, params).map_err(|e| format!("{id}: {e}"))
    }

    /// The caret goes to the end of the BODY: `caret.docEnd` ends the story the caret is in, so a
    /// caret the person left in a header or a footnote is first brought back into the body.
    fn body_end(&mut self) -> Result<(), String> {
        let inspected = self.cmd("document.inspect", json!({}))?;
        let first = inspected
            .get("blocks")
            .and_then(Value::as_array)
            .and_then(|b| b.iter().position(|x| x.get("type").and_then(Value::as_str) == Some("paragraph")));
        if let Some(i) = first {
            let at = json!({"story": "body", "path": [i], "off": 0});
            self.cmd("select.range", json!({"anchor": at, "focus": at}))?;
        }
        self.cmd("caret.docEnd", json!({})).map(drop)
    }

    /// The caret goes to a fresh empty paragraph at the end of the body, where the builder writes.
    fn at_end(&mut self) -> Result<(), String> {
        self.body_end()?;
        let inspected = self.cmd("document.inspect", json!({"text": true}))?;
        let last_is_empty = inspected
            .get("blocks")
            .and_then(Value::as_array)
            .and_then(|b| b.last())
            .is_some_and(|b| b.get("type").and_then(Value::as_str) == Some("paragraph") && b.get("len").and_then(Value::as_u64) == Some(0));
        if !last_is_empty {
            self.cmd("text.newParagraph", json!({}))?;
        }
        Ok(())
    }

    /// The heading colour of the theme in force, the accent a table takes by default.
    fn theme_accent(&self) -> String {
        use letra_doc::props::{CharProps, TextColor};
        let c = self.app.session.doc.styles.resolve_char(Some("Heading1"), &CharProps::default()).color;
        match c {
            TextColor::Rgb(letra_doc::props::Rgb(r, g, b)) => format!("{r:02X}{g:02X}{b:02X}"),
            TextColor::Auto => FALLBACK_ACCENT.into(),
        }
    }

    /// Writes one paragraph at the caret and ends it with a new empty one.
    fn write_para(&mut self, p: &Para<'_>, content: &str) -> Result<(), String> {
        self.cmd("para.reset", json!({}))?;
        self.cmd("para.style", json!({"style": p.style}))?;
        // After the style: setting a style clears the pending character reset.
        self.cmd("format.resetChar", json!({}))?;
        if let Some(props) = &p.props {
            self.cmd("para.set", json!({"props": props}))?;
        }
        if let Some(a) = p.align {
            self.cmd("para.align", json!({"value": a}))?;
        }
        if p.space_after.is_some() || p.space_before.is_some() {
            let mut v = json!({});
            if let Some(n) = p.space_after {
                v["after"] = json!(n);
            }
            if let Some(n) = p.space_before {
                v["before"] = json!(n);
            }
            self.cmd("para.spacing", v)?;
        }
        if let Some(n) = p.size {
            self.cmd("format.size", json!({"size": n}))?;
        }
        if let Some(c) = &p.color {
            self.cmd("format.color", json!({"color": c}))?;
        }
        let styled = matches!(p.style, "Title" | "Subtitle" | "Heading1" | "Heading2" | "Heading3" | "Heading4");
        let (mut bold, mut italic) = (false, false);
        if p.bold {
            self.cmd("format.bold", json!({"value": true}))?;
            bold = true;
        }
        if p.italic {
            self.cmd("format.italic", json!({"value": true}))?;
            italic = true;
        }
        let base = (p.bold, p.italic);
        for seg in segments(content) {
            // A styled paragraph (heading, title) is bold by its style: emphasis only adds to it.
            let (want_b, want_i) = if styled { (bold || seg.bold, seg.italic || base.1) } else { (seg.bold || base.0, seg.italic || base.1) };
            if want_b != bold {
                self.cmd("format.bold", json!({"value": want_b}))?;
                bold = want_b;
            }
            if want_i != italic {
                self.cmd("format.italic", json!({"value": want_i}))?;
                italic = want_i;
            }
            if !seg.text.is_empty() {
                self.cmd("text.insert", json!({"text": seg.text, "raw": true}))?;
            }
        }
        self.cmd("text.newParagraph", json!({}))?;
        Ok(())
    }

    fn write_list(&mut self, items: &[String], numbered: bool) -> Result<(), String> {
        let last = items.len().saturating_sub(1);
        for (i, item) in items.iter().enumerate() {
            if i == 0 {
                self.cmd("para.reset", json!({}))?;
                self.cmd("para.style", json!({"style": "ListParagraph"}))?;
            }
            self.cmd("format.resetChar", json!({}))?;
            // The list carries on from the item before; only the first turns it on.
            if i == 0 {
                if numbered {
                    self.cmd("para.numbering", json!({"kind": "numbered"}))?;
                } else {
                    self.cmd("para.bullets", json!({"kind": "bullet"}))?;
                }
            }
            let mut bold = false;
            let mut italic = false;
            for seg in segments(item) {
                if seg.bold != bold {
                    self.cmd("format.bold", json!({"value": seg.bold}))?;
                    bold = seg.bold;
                }
                if seg.italic != italic {
                    self.cmd("format.italic", json!({"value": seg.italic}))?;
                    italic = seg.italic;
                }
                if !seg.text.is_empty() {
                    self.cmd("text.insert", json!({"text": seg.text, "raw": true}))?;
                }
            }
            self.cmd("text.newParagraph", json!({}))?;
            if i == last {
                // The paragraph the list ended with must not carry on the list.
                self.cmd("para.reset", json!({}))?;
                self.cmd("para.style", json!({"style": "Normal"}))?;
            }
        }
        Ok(())
    }

    fn write_table(&mut self, b: &Value) -> Result<(), String> {
        let raw = b.get("values").and_then(Value::as_array).ok_or("a table needs `values`: an array of rows")?;
        let rows: Vec<Vec<String>> = raw.iter().map(|r| r.as_array().map(|c| c.iter().map(cell_text).collect()).unwrap_or_default()).collect();
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        if rows.is_empty() || cols == 0 {
            return Err("a table needs at least one row with one cell".into());
        }
        if rows.len() > MAX_TABLE_ROWS || cols > MAX_TABLE_COLS {
            return Err(format!(
                "a table holds at most {MAX_TABLE_ROWS} rows and {MAX_TABLE_COLS} columns (got {} rows, {cols} columns): split it",
                rows.len()
            ));
        }
        let rows: Vec<Vec<String>> = rows
            .into_iter()
            .map(|mut r| {
                r.resize(cols, String::new());
                r
            })
            .collect();
        let header = b.get("header").and_then(Value::as_bool).unwrap_or(true);
        let total = b.get("totalRow").and_then(Value::as_bool).unwrap_or(false);
        let accent = hex(b, "accent").unwrap_or_else(|| self.theme_accent());
        self.cmd("para.reset", json!({}))?;
        self.cmd("format.resetChar", json!({}))?;
        self.cmd("para.style", json!({"style": "Normal"}))?;
        self.cmd("insert.spreadsheet", json!({"values": rows, "header": header, "style": "PlainTable1"}))?;
        let t = self.table_index()?;
        self.cmd("table.look", json!({"headerRow": header, "totalRow": total, "bandedRows": true, "firstColumn": false}))?;
        self.cmd("table.cellMargins", json!({"top": CELL_PAD_Y, "bottom": CELL_PAD_Y, "left": CELL_PAD_X, "right": CELL_PAD_X}))?;
        self.cmd("table.autofit", json!({"mode": "window"}))?;
        if header {
            self.cmd("table.selectRow", json!({}))?;
            self.cmd("table.shading", json!({"color": accent}))?;
            self.cmd("format.color", json!({"color": "FFFFFF"}))?;
            self.cmd("format.bold", json!({"value": true}))?;
            self.cmd("table.repeatHeader", json!({"value": true}))?;
        }
        if let Some(widths) = b.get("widths").and_then(Value::as_array) {
            for (c, w) in widths.iter().take(cols).enumerate() {
                let Some(w) = w.as_f64().filter(|w| *w > 10.0) else { continue };
                self.cmd("select.range", json!({"anchor": cell_pos(t, 0, c, 0), "focus": cell_pos(t, 0, c, 0)}))?;
                self.cmd("table.columnWidth", json!({"width": w}))?;
            }
        }
        // Alignment per column: what the call says, else numbers on the right. One cell at a
        // time, so no selection reaches into another column.
        let aligns = b.get("align").and_then(Value::as_array);
        for c in 0..cols {
            let given = aligns.and_then(|a| a.get(c)).and_then(Value::as_str);
            let align = given.unwrap_or(if numeric_column(&rows, c, header) { "right" } else { "left" });
            if align == "left" || rows.len() * cols > 400 {
                continue;
            }
            for r in 0..rows.len() {
                self.cmd("select.range", json!({"anchor": cell_pos(t, r, c, 0), "focus": cell_pos(t, r, c, 0)}))?;
                self.cmd("para.align", json!({"value": align}))?;
            }
        }
        if total {
            let last = rows.len() - 1;
            for (c, cell) in rows[last].iter().enumerate() {
                let len = cell.len();
                self.cmd("select.range", json!({"anchor": cell_pos(t, last, c, 0), "focus": cell_pos(t, last, c, len)}))?;
                self.cmd("format.bold", json!({"value": true}))?;
            }
        }
        self.body_end()?;
        Ok(())
    }

    /// The path of a cell paragraph of the table that was just written, which is the last table
    /// in the body: found from the inspection.
    fn table_index(&mut self) -> Result<u64, String> {
        let inspected = self.cmd("document.inspect", json!({}))?;
        inspected
            .get("blocks")
            .and_then(Value::as_array)
            .and_then(|b| b.iter().rev().find(|x| x.get("type").and_then(Value::as_str) == Some("table")))
            .and_then(|b| b.get("index").and_then(Value::as_u64))
            .ok_or_else(|| "the table was not found after inserting it".into())
    }

    fn write_block(&mut self, b: &Value) -> Result<(), String> {
        let kind = b.get("type").and_then(Value::as_str).ok_or("a block has no `type`")?;
        let content = b.get("text").and_then(Value::as_str).unwrap_or("");
        let accent = hex(b, "accent");
        match kind {
            "cover" => {
                let title = b.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(content);
                let top = Para { style: "Title", space_before: Some(190.0), ..Para::default() };
                self.write_para(&top, title)?;
                if let Some(t) = b.get("subtitle").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.write_para(&Para { style: "Subtitle", ..Para::default() }, t)?;
                }
                if let Some(t) = b.get("author").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    let p = Para { style: "Normal", size: Some(12.0), color: Some("6B7280".into()), space_before: Some(36.0), ..Para::default() };
                    self.write_para(&p, t)?;
                }
                self.cmd("para.reset", json!({}))?;
                self.cmd("insert.pageBreak", json!({}))?;
                self.at_end()?;
            }
            "title" => self.write_para(&Para { style: "Title", ..Para::default() }, content)?,
            "subtitle" => self.write_para(&Para { style: "Subtitle", ..Para::default() }, content)?,
            "heading" => {
                let level = b.get("level").and_then(Value::as_u64).unwrap_or(1).clamp(1, 4);
                let style = format!("Heading{level}");
                self.write_para(&Para { style: &style, ..Para::default() }, content)?;
            }
            "paragraph" | "caption" => {
                let p = Para {
                    style: if kind == "caption" { "Caption" } else { "Normal" },
                    align: b.get("align").and_then(Value::as_str).filter(|a| matches!(*a, "left" | "center" | "right" | "justify")),
                    size: num(b, "size").filter(|n| (6.0..=96.0).contains(n)),
                    color: hex(b, "color"),
                    space_after: num(b, "spaceAfter").filter(|n| (0.0..=200.0).contains(n)),
                    ..Para::default()
                };
                self.write_para(&p, content)?;
            }
            "bullets" | "numbered" => {
                let raw = b.get("items").and_then(Value::as_array).ok_or("a list needs `items`: an array of strings")?;
                if raw.len() > MAX_ITEMS {
                    return Err(format!("a list holds at most {MAX_ITEMS} items (got {}): split it into two lists", raw.len()));
                }
                let items: Vec<String> = raw.iter().map(cell_text).collect();
                if items.is_empty() {
                    return Err("a list needs at least one item".into());
                }
                self.write_list(&items, kind == "numbered")?;
            }
            "quote" => {
                let p = Para {
                    style: "Quote",
                    align: b.get("align").and_then(Value::as_str).filter(|a| matches!(*a, "left" | "center" | "right")),
                    ..Para::default()
                };
                self.write_para(&p, content)?;
                if let Some(by) = b.get("by").and_then(Value::as_str) {
                    let p =
                        Para { style: "Normal", align: p.align.or(Some("right")), size: Some(10.0), color: Some("6B7280".into()), ..Para::default() };
                    self.write_para(&p, &format!("— {by}"))?;
                }
            }
            "callout" => {
                let color = accent.unwrap_or_else(|| self.theme_accent());
                let tint = tint_of(&color);
                let props = json!({
                    "shading": tint,
                    "indentLeft": 10.0,
                    "indentRight": 10.0,
                    "spaceBefore": 8.0,
                    "spaceAfter": 10.0,
                    "borders": {"left": {"style": "single", "width": 3.0, "color": color, "space": 8.0}},
                });
                let body = match b.get("title").and_then(Value::as_str) {
                    Some(t) if !t.is_empty() => format!("**{t}** {content}"),
                    _ => content.to_string(),
                };
                self.write_para(&Para { style: "Normal", props: Some(props), ..Para::default() }, &body)?;
            }
            "table" => {
                self.write_table(b)?;
                self.at_end()?;
            }
            "divider" => {
                self.cmd("para.reset", json!({}))?;
                self.cmd("insert.horizontalLine", json!({}))?;
                self.at_end()?;
            }
            "pageBreak" => {
                self.cmd("insert.pageBreak", json!({}))?;
                self.at_end()?;
            }
            "toc" => {
                if let Some(t) = b.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.write_para(&Para { style: "TOCHeading", ..Para::default() }, t)?;
                }
                let levels = b.get("levels").and_then(Value::as_u64).unwrap_or(3).clamp(1, 4);
                self.cmd(
                    "references.toc",
                    json!({"levels": levels, "title": "", "pageNumbers": true, "rightAlign": true, "tabLeader": "dot", "hyperlinks": true}),
                )?;
                self.at_end()?;
            }
            other => {
                return Err(format!(
                    "unknown block type `{other}`: use cover, title, subtitle, heading, paragraph, bullets, numbered, quote, callout, table, caption, divider, pageBreak or toc"
                ));
            }
        }
        Ok(())
    }

    /// Applies the look: theme, style set, spacing, fonts, accent, sizes.
    pub(super) fn apply_design(&mut self, d: &Value) -> Result<Vec<&'static str>, String> {
        let mut done = Vec::new();
        if let Some(t) = d.get("theme").and_then(Value::as_str) {
            self.cmd("design.theme", json!({"name": t}))?;
            done.push("theme");
        }
        if let Some(s) = d.get("styleSet").and_then(Value::as_str) {
            self.cmd("design.styleSet", json!({"name": s}))?;
            done.push("styleSet");
        }
        if let Some(s) = d.get("spacing").and_then(Value::as_str) {
            self.cmd("design.paragraphSpacing", json!({"value": s}))?;
            done.push("spacing");
        }
        let hf = d.get("headingFont").and_then(Value::as_str).filter(|f| !f.trim().is_empty());
        let bf = d.get("bodyFont").and_then(Value::as_str).filter(|f| !f.trim().is_empty());
        if hf.is_some() || bf.is_some() {
            // Whichever one the call leaves out keeps the theme's current font.
            let heading = hf.map(str::to_string).unwrap_or_else(|| self.app.session.doc.settings.major_font.to_string());
            let body = bf.map(str::to_string).unwrap_or_else(|| self.app.session.doc.settings.minor_font.to_string());
            let p = json!({"heading": heading, "body": body});
            self.cmd("design.themeFonts", p)?;
            done.push("fonts");
        }
        if let Some(c) = hex(d, "accent") {
            for style in ["Title", "Heading1", "Heading2", "Heading3", "Heading4"] {
                self.cmd("styles.modify", json!({"style": style, "chr": {"color": c}}))?;
            }
            done.push("accent");
        }
        let size = num(d, "bodySize").filter(|n| (8.0..=16.0).contains(n));
        let line = num(d, "lineSpacing").filter(|n| (0.9..=3.0).contains(n));
        if size.is_some() || line.is_some() {
            let mut p = json!({"style": "Normal"});
            if let Some(s) = size {
                p["chr"] = json!({"size": s});
            }
            if let Some(l) = line {
                p["para"] = json!({"lineSpacing": {"rule": "multiple", "value": l}});
            }
            self.cmd("styles.modify", p)?;
            done.push("body");
        }
        match d.get("pageColor").and_then(Value::as_str) {
            Some("none") => {
                self.cmd("design.pageColor", json!({"color": Value::Null}))?;
                done.push("pageColor");
            }
            Some(_) => {
                if let Some(c) = hex(d, "pageColor") {
                    self.cmd("design.pageColor", json!({"color": c}))?;
                    done.push("pageColor");
                }
            }
            None => {}
        }
        Ok(done)
    }

    pub(super) fn build_document(&mut self, input: &Value) -> Result<Value, String> {
        let blocks = input.get("blocks").and_then(Value::as_array).ok_or("`blocks` is missing; give an array of blocks")?;
        if blocks.is_empty() {
            return Err("`blocks` is empty: there is nothing to write".into());
        }
        if blocks.len() > MAX_BLOCKS {
            return Err(format!("{} blocks is too many for one call (at most {MAX_BLOCKS}): write the document in parts", blocks.len()));
        }
        let toc = blocks.iter().any(|b| b.get("type").and_then(Value::as_str) == Some("toc"));
        if let Some(d) = input.get("design") {
            self.apply_design(d)?;
        }
        if let Some(p) = input.get("page") {
            if let Some(m) = p.get("margins").and_then(Value::as_str) {
                self.cmd("layout.margins", json!({"preset": m}))?;
            }
            if let Some(o) = p.get("orientation").and_then(Value::as_str) {
                self.cmd("layout.orientation", json!({"value": o}))?;
            }
        }
        if input.get("replace").and_then(Value::as_bool).unwrap_or(false) {
            self.cmd("document.setText", json!({"text": ""}))?;
        }
        self.at_end()?;
        for (i, b) in blocks.iter().enumerate() {
            self.write_block(b).map_err(|e| format!("block {i}: {e}"))?;
        }
        // Do not leave a stray empty paragraph after text; a table needs the one it has.
        let inspected = self.cmd("document.inspect", json!({}))?;
        let all = inspected.get("blocks").and_then(Value::as_array).cloned().unwrap_or_default();
        let n = all.len();
        let trailing_empty =
            all.last().is_some_and(|b| b.get("type").and_then(Value::as_str) == Some("paragraph") && b.get("len").and_then(Value::as_u64) == Some(0));
        let after_table = n >= 2 && all.get(n - 2).is_some_and(|b| b.get("type").and_then(Value::as_str) == Some("table"));
        if trailing_empty && n >= 2 && !after_table {
            self.body_end()?;
            self.cmd("text.backspace", json!({}))?;
        }
        self.header_and_footer(input)?;
        if toc {
            self.cmd("references.toc", json!({}))?;
        }
        self.cmd("caret.docStart", json!({}))?;
        let after = self.cmd("document.inspect", json!({}))?;
        Ok(
            json!({"written": blocks.len(), "blocks": after.get("blocks").and_then(Value::as_array).map_or(0, Vec::len), "pages": after.get("pages"), "words": after.get("words")}),
        )
    }

    fn header_and_footer(&mut self, input: &Value) -> Result<(), String> {
        let header = input.get("header").and_then(Value::as_str).filter(|t| !t.is_empty());
        let footer = input.get("footer").and_then(Value::as_str).filter(|t| !t.is_empty());
        let numbers = input.get("pageNumbers").and_then(Value::as_bool).unwrap_or(false);
        if let Some(h) = header {
            self.cmd("insert.header", json!({"text": h}))?;
            self.cmd("insert.closeHeader", json!({}))?;
        }
        match (footer, numbers) {
            (Some(f), true) => {
                self.cmd("insert.footer", json!({"text": f}))?;
                self.cmd("insert.closeHeader", json!({}))?;
                self.cmd("insert.pageNumber", json!({"position": "bottom", "align": "right"}))?;
            }
            (Some(f), false) => {
                self.cmd("insert.footer", json!({"text": f}))?;
                self.cmd("insert.closeHeader", json!({}))?;
            }
            (None, true) => {
                self.cmd("insert.footer", json!({"preset": "pageNumber"}))?;
                self.cmd("insert.closeHeader", json!({}))?;
            }
            (None, false) => {}
        }
        Ok(())
    }

    pub(super) fn style_blocks(&mut self, input: &Value) -> Result<Value, String> {
        let from = input.get("from").and_then(Value::as_u64).ok_or("`from` is missing; it must be a block index")? as usize;
        let to = input.get("to").and_then(Value::as_u64).map_or(from, |n| n as usize);
        if to < from || to - from > 500 {
            return Err("`to` must be from `from` up to 500 blocks later".into());
        }
        let inspected = self.cmd("document.inspect", json!({}))?;
        let blocks = inspected.get("blocks").and_then(Value::as_array).cloned().unwrap_or_default();
        let last = blocks.get(to).ok_or_else(|| format!("there is no block {to}: the document has {}", blocks.len()))?;
        if blocks.get(from).is_none() {
            return Err(format!("there is no block {from}: the document has {}", blocks.len()));
        }
        if blocks.iter().take(to + 1).skip(from).any(|b| b.get("type").and_then(Value::as_str) == Some("table")) {
            return Err("the range holds a table: style the paragraphs around it, or format its cells with run_commands".into());
        }
        let end = last.get("len").and_then(Value::as_u64).unwrap_or(0) as usize;
        let pos = |i: usize, off: usize| json!({"story": "body", "path": [i], "off": off});
        self.cmd("select.range", json!({"anchor": pos(from, 0), "focus": pos(to, end)}))?;
        if let Some(s) = input.get("style").and_then(Value::as_str) {
            self.cmd("para.style", json!({"style": s}))?;
        }
        if let Some(a) = input.get("align").and_then(Value::as_str) {
            self.cmd("para.align", json!({"value": a}))?;
        }
        let (before, after) = (num(input, "spaceBefore"), num(input, "spaceAfter"));
        if before.is_some() || after.is_some() {
            let mut v = json!({});
            if let Some(n) = before {
                v["before"] = json!(n);
            }
            if let Some(n) = after {
                v["after"] = json!(n);
            }
            self.cmd("para.spacing", v)?;
        }
        if let Some(l) = num(input, "lineSpacing") {
            self.cmd("para.lineSpacing", json!({"value": l}))?;
        }
        if let Some(n) = num(input, "size") {
            self.cmd("format.size", json!({"size": n}))?;
        }
        if let Some(c) = hex(input, "color") {
            self.cmd("format.color", json!({"color": c}))?;
        }
        for key in ["bold", "italic"] {
            if let Some(v) = input.get(key).and_then(Value::as_bool) {
                self.cmd(&format!("format.{key}"), json!({"value": v}))?;
            }
        }
        // `para.bullets` and `para.numbering` toggle, so a paragraph that is already in a list
        // would lose it: each one is changed only when it needs to be, one paragraph at a time.
        if let Some(kind) = input.get("list").and_then(Value::as_str) {
            let now = self.cmd("document.inspect", json!({"text": false}))?;
            let blocks = now.get("blocks").and_then(Value::as_array).cloned().unwrap_or_default();
            for i in from..=to {
                let in_list = blocks.get(i).is_some_and(|b| b.get("list").is_some());
                let (id, params) = match (kind, in_list) {
                    ("bullets", false) => ("para.bullets", json!({"kind": "bullet"})),
                    ("numbered", false) => ("para.numbering", json!({"kind": "numbered"})),
                    ("none", true) => ("para.bullets", json!({"off": true})),
                    _ => continue,
                };
                let len = blocks.get(i).and_then(|b| b.get("len")).and_then(Value::as_u64).unwrap_or(0) as usize;
                self.cmd("select.range", json!({"anchor": pos(i, 0), "focus": pos(i, len)}))?;
                self.cmd(id, params)?;
            }
        }
        self.cmd("select.collapse", json!({}))?;
        Ok(json!({"styled": to - from + 1, "from": from, "to": to}))
    }

    pub(super) fn run_commands(&mut self, input: &Value) -> Result<Value, String> {
        let list = input.get("commands").and_then(Value::as_array).ok_or("`commands` is missing; give an array of {command, params}")?;
        if list.is_empty() || list.len() > MAX_BATCH {
            return Err(format!("give between 1 and {MAX_BATCH} commands (got {})", list.len()));
        }
        let mut results = Vec::new();
        for (i, item) in list.iter().enumerate() {
            let id = str_arg(item, "command").map_err(|e| format!("command {i}: {e}"))?;
            if forbidden(id) {
                return Err(format!("command {i}: `{id}` is not available to the assistant: files, windows and printing are the person's to handle"));
            }
            let params = item.get("params").cloned().unwrap_or_else(|| json!({}));
            self.cmd(id, params).map_err(|e| format!("command {i} ({id}): {e}"))?;
            results.push(id.to_string());
        }
        Ok(json!({"ran": results}))
    }

    pub(super) fn review_document(&mut self) -> Result<Value, String> {
        self.app.execute("review.design", json!({})).map_err(|e| format!("review.design: {e}"))
    }

    /// The automatic check after changes: what is wrong with the look, in a few lines, or `None`
    /// when it reads as finished.
    pub(super) fn review_lines(&mut self) -> Option<String> {
        let r = self.app.execute("review.design", json!({})).ok()?;
        let list = r.get("findings")?.as_array()?;
        if list.is_empty() {
            return None;
        }
        let es = self.lang == nodalia_assistant::Lang::Spanish;
        let mut out = String::from(if es {
            "Revisión automática del diseño. Corrige esto con las herramientas (por ejemplo style_blocks) y vuelve a revisar:\n"
        } else {
            "Automatic design check. Fix these with the tools (for example style_blocks) and check again:\n"
        });
        for f in list.iter().take(REVIEW_LINES) {
            let at = f.get("at").and_then(Value::as_u64).map(|n| format!("[{n}] ")).unwrap_or_default();
            let issue = f.get("issue").and_then(Value::as_str).unwrap_or("");
            let fix = f.get("fix").and_then(Value::as_str).unwrap_or("");
            out.push_str(&format!("- {at}{}. {}\n", clip(issue, 140), clip(fix, 140)));
        }
        Some(out)
    }
}

/// A place in the first paragraph of a cell of table `t`.
fn cell_pos(t: u64, row: usize, col: usize, off: usize) -> Value {
    json!({"story": "body", "path": [t, row, col, 0], "off": off})
}

/// A light tint of `rgb` (RRGGBB) for a callout's background: 90 % white.
fn tint_of(rgb: &str) -> String {
    let n = |i: usize| rgb.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0);
    let mix = |c: u8| ((u16::from(c) * 10 + 255 * 90) / 100) as u8;
    format!("{:02X}{:02X}{:02X}", mix(n(0)), mix(n(2)), mix(n(4)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emphasis_markers_split_the_text() {
        let s = segments("A **bold** and *slanted* word");
        let got: Vec<(&str, bool, bool)> = s.iter().map(|x| (x.text.as_str(), x.bold, x.italic)).collect();
        assert_eq!(got, [("A ", false, false), ("bold", true, false), (" and ", false, false), ("slanted", false, true), (" word", false, false)]);
    }

    #[test]
    fn unbalanced_markers_stay_text() {
        let s = segments("2 * 3 = 6 and snake_case_name");
        assert_eq!(s.len(), 1, "{:?}", s.iter().map(|x| x.text.clone()).collect::<Vec<_>>());
        assert_eq!(s[0].text, "2 * 3 = 6 and snake_case_name");
    }

    #[test]
    fn numbers_are_found_in_a_column() {
        let rows = vec![vec!["Region".into(), "Sales".into()], vec!["North".into(), "1,200".into()], vec!["South".into(), "12%".into()]];
        assert!(!numeric_column(&rows, 0, true));
        assert!(numeric_column(&rows, 1, true));
    }

    #[test]
    fn a_tint_is_light() {
        assert_eq!(tint_of("000000"), "E5E5E5");
        assert_eq!(tint_of("FFFFFF"), "FFFFFF");
    }
}
