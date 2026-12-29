//! Moving a diagram on the tablet (user report 2026-12-29: it could not be moved): finger and pen, both views, with
//! and without "Nur der Stift zeichnet", through whole editor frames.
use super::super::super::test_util::editor_with;
use super::*;

/// What happened to the coordinate system before the finger or pen goes for it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Before {
    Inserted,
    PenTap,
    FingerTap,
    /// Not selected, but the pen was last in it: its faint handles show.
    Focus,
    /// Neither selected nor in focus: no handles.
    Bare,
}

struct Tablet {
    ed: Editor,
    ctx: egui::Context,
    icons: crate::icons::Icons,
    /// Seconds; a frame takes 16 ms.
    time: f64,
    chart: String,
}

impl Tablet {
    fn new(one_note: bool, stylus_only: bool) -> Self {
        let mut ed = editor_with(serde_json::json!([]), Tool::Pen("BALLPOINT"));
        ed.one_note_layout = one_note;
        ed.stylus_only = stylus_only;
        // Clear of the tool bars of the classic view.
        ed.offset = vec2(220., 0.);
        ed.insert_coordinate_system(Some((110., 200.)));
        let chart = ed.sel[0].clone();
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        Theme::LIGHT.apply(&ctx);
        let mut t = Self {
            ed,
            ctx,
            icons: Default::default(),
            time: 1.,
            chart,
        };
        t.frame(vec![], vec![]);
        t.frame(vec![], vec![]);
        t
    }

    fn frame(&mut self, events: Vec<Event>, samples: Vec<Sample>) {
        self.time += 0.016;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut out = self.ctx.run_ui(input, |ui| {
            let pen = PenFrame {
                samples: samples.clone(),
                near: false,
            };
            self.ed
                .editor_ui(ui, &Theme::LIGHT, &mut self.icons, &pen, false);
        });
        out.textures_delta.clear();
    }

    fn sample(&mut self, src: Source, phase: Phase, pos: Pos2) {
        let sample = Sample {
            pos,
            src,
            phase,
            time_ms: None,
            captured_at: None,
            pressure: 0.5,
        };
        self.frame(vec![], vec![sample]);
    }

    fn tap(&mut self, src: Source, pos: Pos2) {
        self.sample(src, Phase::Down, pos);
        self.sample(src, Phase::Up, pos);
        self.pause();
    }

    fn drag(&mut self, src: Source, from: Pos2, delta: Vec2) {
        self.sample(src, Phase::Down, from);
        for i in 1..=4 {
            self.sample(src, Phase::Move, from + delta * (i as f32 / 4.));
        }
        self.sample(src, Phase::Up, from + delta);
    }

    /// Long enough that nothing counts as a double tap or as the resting hand.
    fn pause(&mut self) {
        self.time += 3.;
        self.frame(vec![], vec![]);
    }

    fn axes(&self) -> Axes {
        chart_axes(&self.ed, &self.chart)
    }

    fn at(&self, p: [f64; 2]) -> Pos2 {
        let view = self.ed.view(self.ed.canvas_rect.unwrap());
        view.to_screen(p[0] as f32, p[1] as f32)
    }

    fn grip(&self, grip: ChartGrip) -> Pos2 {
        let px = 1. / f64::from(self.ed.zoom);
        let all = chart_grips::grips(&self.axes(), px);
        self.at(all.into_iter().find(|(g, _)| *g == grip).unwrap().1)
    }

    fn prepare(&mut self, before: Before) {
        if before != Before::Inserted {
            self.ed.sel.clear();
            self.ed.pinch_selection.clear();
            self.ed.signal.focus = None;
        }
        let axis = self.at(self.axes().page([3.5, 0.]));
        match before {
            Before::PenTap => self.tap(Source::Stift, axis),
            Before::FingerTap => self.tap(Source::Touch, axis),
            Before::Focus => {
                let inside = self.axes().page([3.3, 1.3]);
                self.ed.focus_at(inside);
            }
            Before::Inserted | Before::Bare => {}
        }
        self.pause();
        let selected = !matches!(before, Before::Focus | Before::Bare);
        assert_eq!(self.ed.sel.len(), usize::from(selected), "{before:?}");
    }

    /// Chart corner, page offset, zoom and number of elements: what a gesture may change.
    fn state(&self) -> ([f64; 2], Vec2, f32, usize) {
        let g = self.axes().geo().clone();
        (
            [g.x, g.y],
            self.ed.offset,
            self.ed.zoom,
            self.ed.elements().len(),
        )
    }
}

const BY: Vec2 = vec2(70., 50.);

fn moves(one_note: bool, stylus_only: bool) {
    let mut failures = Vec::new();
    for before in [
        Before::Inserted,
        Before::PenTap,
        Before::FingerTap,
        Before::Focus,
    ] {
        // A finger that draws taps no object.
        if before == Before::FingerTap && !stylus_only {
            continue;
        }
        for src in [Source::Touch, Source::Stift] {
            for spot in ["handle", "handle's edge", "frame"] {
                if spot == "frame" && before == Before::Focus {
                    continue;
                }
                let mut t = Tablet::new(one_note, stylus_only);
                t.prepare(before);
                let g = t.axes().geo().clone();
                let from = match spot {
                    "handle" => t.grip(ChartGrip::Move),
                    // 48 dp for a finger: 24 to each side.
                    "handle's edge" if src == Source::Touch => {
                        t.grip(ChartGrip::Move) - vec2(23., 0.)
                    }
                    "handle's edge" => t.grip(ChartGrip::Move) - vec2(11., 0.),
                    _ => t.at([g.x + 0.8 * g.w, g.y + g.h]),
                };
                let (corner, offset, zoom, count) = t.state();
                let undo = t.ed.undo.len();
                t.drag(src, from, BY);
                let after = t.state();
                let by = [0, 1].map(|i| (after.0[i] - corner[i]) * f64::from(zoom));
                let moved = (by[0] - 70.).abs() < 14. && (by[1] - 50.).abs() < 14.;
                if !moved
                    || (after.1, after.2, after.3) != (offset, zoom, count)
                    || t.ed.undo.len() != undo + 1
                {
                    failures.push(format!("{before:?} {src:?} {spot}: {by:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_chart_moves_in_the_classic_view_when_only_the_pen_draws() {
    moves(false, true);
}

#[test]
fn a_chart_moves_in_the_classic_view_when_fingers_draw() {
    moves(false, false);
}

#[test]
fn a_chart_moves_in_the_ribbon_view_when_only_the_pen_draws() {
    moves(true, true);
}

#[test]
fn a_chart_moves_in_the_ribbon_view_when_fingers_draw() {
    moves(true, false);
}

/// Inside the chart nothing changes: the pen writes, the finger pans (or draws, when fingers draw). Without handles
/// in sight a finger at the corner pans too.
#[test]
fn inside_a_chart_the_pen_still_writes_and_the_finger_still_pans() {
    for stylus_only in [true, false] {
        for src in [Source::Touch, Source::Stift] {
            for (before, corner) in [(Before::Inserted, false), (Before::Bare, true)] {
                if corner && src == Source::Stift {
                    continue;
                }
                let mut t = Tablet::new(true, stylus_only);
                t.prepare(before);
                let from = if corner {
                    t.grip(ChartGrip::Move)
                } else {
                    t.at(t.axes().page([3.3, 1.3]))
                };
                let old = t.state();
                t.drag(src, from, BY);
                let new = t.state();
                assert_eq!(old.0, new.0, "{src:?} {before:?}: the chart stays");
                let pans = src == Source::Touch && stylus_only;
                assert_eq!(old.1 != new.1, pans, "{src:?} {before:?}: panned");
                assert_eq!(new.3 - old.3, usize::from(!pans), "{src:?} {before:?}");
            }
        }
    }
}

/// Two fingers zoom the page, also when the first one lands on a handle or the frame.
#[test]
fn two_fingers_on_a_chart_zoom_the_page_and_leave_the_chart() {
    use egui::TouchPhase::{End, Move, Start};
    let touch = |id: u64, phase, pos| Event::Touch {
        device_id: egui::TouchDeviceId(3),
        id: egui::TouchId(id),
        phase,
        pos,
        force: None,
    };
    let sample = |phase, pos| Sample {
        pos,
        src: Source::Touch,
        phase,
        time_ms: None,
        captured_at: None,
        pressure: 0.5,
    };
    for spot in ["handle", "frame"] {
        let mut t = Tablet::new(true, true);
        t.prepare(Before::Inserted);
        let g = t.axes().geo().clone();
        let a = match spot {
            "handle" => t.grip(ChartGrip::Move),
            _ => t.at([g.x + 0.8 * g.w, g.y + g.h]),
        };
        let b = a + vec2(120., 40.);
        let old = t.state();
        let undo = t.ed.undo.len();
        t.frame(
            vec![Event::PointerMoved(a), touch(1, Start, a)],
            vec![sample(Phase::Down, a)],
        );
        assert!(
            t.ed.drag_sel.is_some(),
            "{spot}: one finger moves the chart"
        );
        t.frame(
            vec![touch(1, Move, a), touch(2, Start, b)],
            vec![sample(Phase::Move, a)],
        );
        for i in 1..=8 {
            let d = vec2(9., 3.) * i as f32;
            t.frame(
                vec![touch(1, Move, a - d), touch(2, Move, b + d)],
                vec![sample(Phase::Move, a - d)],
            );
        }
        let d = vec2(72., 24.);
        t.frame(
            vec![touch(1, End, a - d), touch(2, End, b + d)],
            vec![sample(Phase::Up, a - d)],
        );
        let new = t.state();
        assert_eq!(old.0, new.0, "{spot}: the chart stays");
        assert!(new.2 > old.2 * 1.3, "{spot}: {} → {}", old.2, new.2);
        assert_eq!(t.ed.undo.len(), undo, "{spot}: nothing to undo");
    }
}

/// The size handle and the arrow tip answer to a finger right after inserting as well.
#[test]
fn a_finger_resizes_a_chart_that_was_just_inserted() {
    let mut t = Tablet::new(true, true);
    t.prepare(Before::Inserted);
    let old = t.axes().geo().clone();
    t.drag(Source::Touch, t.grip(ChartGrip::Resize), BY);
    let new = t.axes().geo().clone();
    assert!(new.w > old.w + 20. && new.h > old.h + 20.);
    assert_eq!((new.x, new.y), (old.x, old.y));
    t.pause();
    let range = t.axes().x_range();
    let tip = t.grip(ChartGrip::Axis(AxisEnd::XMax));
    t.drag(Source::Touch, tip, vec2(90., 0.));
    assert!(t.axes().x_range().1 > range.1);
}

/// A chart made from a table is a picture; it follows finger and pen in every setting.
#[test]
fn a_table_chart_follows_finger_and_pen() {
    for one_note in [false, true] {
        for stylus_only in [true, false] {
            for src in [Source::Touch, Source::Stift] {
                let mut t = Tablet::new(one_note, stylus_only);
                t.ed.elements_mut().clear();
                t.ed.invalidate_shapes();
                let table = crate::host::PickedFile {
                    name: "m.csv".into(),
                    bytes: b"t;U\r\n0;1,5\r\n1;1,6\r\n2;1,8\r\n".to_vec(),
                    path: None,
                };
                t.ed.import_table(table).unwrap();
                let table = t.ed.sel[0].clone();
                t.ed.insert_chart(&table, None, kritzl_core::chart::ChartKind::Line)
                    .unwrap();
                (t.ed.fit_pending, t.ed.zoom) = (false, 1.);
                t.ed.offset = vec2(220., 0.);
                t.pause();
                let id = t.ed.selected_chart().unwrap().0;
                let place = |ed: &Editor| {
                    ed.elements()
                        .iter()
                        .find_map(|e| match e {
                            Element::Image(i) if i.id == id => Some([i.x, i.y, i.w, i.h]),
                            _ => None,
                        })
                        .unwrap()
                };
                let [x, y, w, h] = place(&t.ed);
                let from = t.at([x + w / 2., y + h / 2.]);
                let count = t.ed.elements().len();
                t.drag(src, from, BY);
                let new = place(&t.ed);
                assert!(
                    new[0] > x + 20. && new[1] > y + 10. && t.ed.elements().len() == count,
                    "ribbon {one_note}, only pen {stylus_only}, {src:?}: {:?} → {new:?}",
                    [x, y]
                );
            }
        }
    }
}
