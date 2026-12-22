//! Ink drawn with the pen of a tablet, through whole headless frames: every point it reports, the
//! dot of a tap and its eraser end.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use egui::{Event, Modifiers, Pen, PenTool, PointerButton, Pos2, vec2};
use serde_json::json;

use crate::{Services, WordApp};

type Harness = egui_kittest::Harness<'static, WordApp>;

fn harness() -> Harness {
    let mut app = WordApp::new(letra_engine::Session::new(letra_doc::Document::new()), Services::default());
    app.run("draw.pen", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(6);
    h
}

fn frame(h: &mut Harness, events: impl IntoIterator<Item = Event>) {
    events.into_iter().for_each(|e| h.event(e));
    h.run_steps(1);
}

fn pen(tool: PenTool, pressure: f32) -> Event {
    Event::Pen(Some(Pen { tool, in_contact: pressure > 0.0, pressure: Some(pressure), ..Default::default() }))
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// `points` reports along `path` (0 to 1) inside one frame.
fn stroke(h: &mut Harness, tool: PenTool, path: impl Fn(f32) -> Pos2, points: usize) {
    frame(h, [pen(tool, 0.0), Event::PointerMoved(path(0.0))]);
    frame(h, [pen(tool, 0.5), button(path(0.0), true)]);
    frame(h, (1..=points).flat_map(|k| [pen(tool, 0.5), Event::PointerMoved(path(k as f32 / points as f32))]).collect::<Vec<_>>());
    frame(h, [pen(tool, 0.0), button(path(1.0), false)]);
}

/// How many points each ink stroke of the first page has, and the size of its frame.
fn strokes(h: &mut Harness) -> Vec<(usize, f32, f32)> {
    let s = &mut h.state_mut().session;
    let layout = s.layout();
    let ink = letra_engine::cmd::draw::ink_on(s, &layout, 0);
    ink.iter().map(|k| (k.freeform.paths.iter().map(|p| p.pts.len()).sum(), k.rect.w, k.rect.h)).collect()
}

#[test]
fn the_pen_of_a_tablet_draws_dots_and_erases() {
    let mut h = harness();
    let c = h.state().canvas.page_rects[0].center_top() + vec2(0.0, 350.0);
    // Half a circle inside one frame: with one point a frame it was a flat line.
    let arc = |t: f32| c + 120.0 * egui::Vec2::angled(std::f32::consts::PI * (1.0 + t));
    stroke(&mut h, PenTool::Tip, arc, 60);
    let drawn = strokes(&mut h);
    let [(points, w, height)] = drawn[..] else { panic!("one stroke: {drawn:?}") };
    assert!(points >= 50, "{points} points");
    assert!((height / w - 0.5).abs() < 0.03, "a half circle: {w} × {height}");
    stroke(&mut h, PenTool::Tip, |_| c + vec2(0.0, 60.0), 0);
    assert_eq!(strokes(&mut h).len(), 2, "a tap leaves a dot");
    // Down through the top of the arc inside one frame, with the pen still in hand.
    stroke(&mut h, PenTool::Eraser, |t| c - vec2(0.0, 150.0 - 100.0 * t), 50);
    assert_eq!(strokes(&mut h).len(), 1, "the arc is gone, the dot stays");
    // The tip draws again.
    stroke(&mut h, PenTool::Tip, arc, 60);
    assert_eq!(strokes(&mut h).len(), 2);
}
