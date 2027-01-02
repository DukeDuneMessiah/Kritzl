//! Math mode in the editor: after every finished pen stroke the core (`kritzl_core::math_mode`) checks whether it
//! becomes a fraction bar, a root or a double underline, and the UI applies the plan as one undo step. Adjusted
//! characters carry a mark in the notebook (`math`); the flags are derived from it and thus survive restart, moving
//! and undo.
use super::*;
use kritzl_core::math_mode::{self as math, Ink};
use std::collections::HashSet;

/// Neighbors within this distance (page points) are included in the check.
const WINDOW: f64 = 150.0;

#[derive(Default)]
pub(super) struct MathState {
    /// Reason why nothing was adjusted last time (for debugging).
    pub(super) note: Option<String>,
    /// Individual math mode functions switched off (menu on long press on "Mathe"). Default: all on.
    pub(super) no_root: bool,
    pub(super) no_bar: bool,
    pub(super) no_underline: bool,
    pub(super) no_equals: bool,
    pub(super) no_compare: bool,
    pub(super) no_implies: bool,
    pub(super) no_brackets: bool,
    /// The choice in the menu changed; the host puts it into the settings ([`Editor::take_math_off`]).
    off_changed: bool,
    /// Recognized signs stay handwriting, only smoothed (setting `mathSignInk`).
    sign_ink: bool,
    /// The choice was changed in the menu: written back into the settings.
    pub(super) sign_ink_changed: bool,
    /// Kind of the held sign that stays handwriting; a stroke does not say what it was recognized as.
    pub(super) held_sign: Option<&'static str>,
    /// Does the held line stand right at writing? Checked once per wait (start of the wait, answer).
    pub(super) line_by_writing: Option<(u64, bool)>,
}

/// Names of the functions in the setting `mathOff`, in the order of [`Editor::math_off`].
const OFF_NAMES: [&str; 7] = [
    "root",
    "bar",
    "underline",
    "equals",
    "compare",
    "implies",
    "brackets",
];

fn pts_f32(p: &[f64]) -> Vec<f32> {
    p.iter().map(|v| *v as f32).collect()
}

/// Handwritten example for the math mode preview in the settings (user feedback 2026-11-19: the old picture was no
/// real demonstration): a fraction with a slanted, too long bar, an equals sign of two crooked strokes, a root over
/// "x" and a double underline. Returns the raw strokes in writing order and the page after math mode, computed once
/// with the real rules of the core (`try_math`).
pub(crate) fn math_demo() -> &'static (Vec<Element>, Vec<Element>) {
    static DEMO: std::sync::OnceLock<(Vec<Element>, Vec<Element>)> = std::sync::OnceLock::new();
    DEMO.get_or_init(|| {
        const BLUE: u32 = 0xff4c95ff;
        let stroke = |id: &str, pts: &[(f64, f64)]| -> Element {
            // Hand-drawn: 10 points per segment with a slight tremor.
            let mut p = Vec::new();
            for (i, w) in pts.windows(2).enumerate() {
                for j in 0..10 {
                    let f = f64::from(j) / 10.0;
                    p.extend([
                        w[0].0 + (w[1].0 - w[0].0) * f,
                        w[0].1
                            + (w[1].1 - w[0].1) * f
                            + 0.25 * f64::from((i + j as usize) as i32 % 3 - 1),
                        0.55,
                    ]);
                }
            }
            let last = pts[pts.len() - 1];
            p.extend([last.0, last.1, 0.55]);
            serde_json::from_value(serde_json::json!({
                "t":"s","id":id,"pen":"FOUNTAIN","c":BLUE as i32,"w":1.4,"p":p
            }))
            .expect("Strich")
        };
        let ink = super::handwriting::ink;
        // Order as a hand writes it, so that every rule shows: numerator "x²", a crooked bar, denominator "2x" (the
        // bar straightens), "+1" after the numerator (the bar grows with it), equals sign, "x" with a root sign around
        // it (the root wraps it), double underline below.
        // Spacing as on paper: numerator and denominator a few points above and below the bar.
        let numerator = ink("zaehler", "x²+1", 100.0, 238.0, 22.0, BLUE);
        let first = super::handwriting::script("x²", 100.0, 238.0, 22.0).len();
        let mut strokes: Vec<Element> = numerator[..first].to_vec();
        strokes.push(stroke(
            "bruch",
            &[(92.0, 248.0), (112.0, 246.5), (136.0, 244.5)],
        ));
        strokes.extend(ink("nenner", "2x", 104.0, 270.0, 22.0, BLUE));
        strokes.extend(numerator[first..].iter().cloned().map(|mut e| {
            if let Element::Stroke(s) = &mut e {
                s.id = s.id.replace("zaehler", "zaehler2");
            }
            e
        }));
        strokes.push(stroke("gleich1", &[(206.0, 243.0), (228.0, 241.5)]));
        strokes.push(stroke("gleich2", &[(207.0, 253.0), (230.0, 252.0)]));
        // "x" first, then the root sign around it in one stroke: short tick, down into the V, up to the overbar,
        // along it and a small drop at the end.
        strokes.extend(ink("radikand", "x", 266.0, 254.0, 22.0, BLUE));
        strokes.push(stroke(
            "wurzel",
            &[
                (250.0, 248.5),
                (253.5, 246.0),
                (258.5, 256.0),
                (263.5, 236.5),
                (278.0, 237.5),
                (293.0, 236.5),
                (293.5, 240.5),
            ],
        ));
        // Result double underlined: two crooked lines directly below the root.
        strokes.push(stroke(
            "unter1",
            &[(250.0, 261.0), (266.0, 263.0), (283.0, 260.5)],
        ));
        strokes.push(stroke(
            "unter2",
            &[(251.0, 267.5), (268.0, 269.5), (285.0, 268.0)],
        ));
        let meta: kritzl_core::DocMeta = serde_json::from_value(serde_json::json!({
            "id": "mathe-vorschau", "pages": [{"id": "p", "w": 600, "h": 800, "tpl": "BLANK"}]
        }))
        .expect("Seite");
        let mut ed = Editor::new(KritzlFile::new(meta), None);
        ed.math_mode = true;
        for st in &strokes {
            if !ed.try_math(st) {
                ed.append_element(st.clone());
            }
        }
        (strokes, ed.elements().to_vec())
    })
}

/// Automatic cleanup works with handwritten ink. A patterned pen is an explicit visual choice.
fn math_ink(stroke: &kritzl_core::model::Stroke) -> bool {
    stroke.pen != "HIGHLIGHTER" && crate::ink::dash_kind(stroke.d) == 0
}

impl Editor {
    /// The switched-off functions, in the order of [`OFF_NAMES`].
    pub(super) fn math_off(&self) -> [bool; 7] {
        let m = &self.math;
        [
            m.no_root,
            m.no_bar,
            m.no_underline,
            m.no_equals,
            m.no_compare,
            m.no_implies,
            m.no_brackets,
        ]
    }

    pub(super) fn set_math_off(&mut self, off: [bool; 7]) {
        let m = &mut self.math;
        [
            m.no_root,
            m.no_bar,
            m.no_underline,
            m.no_equals,
            m.no_compare,
            m.no_implies,
            m.no_brackets,
        ] = off;
    }

    /// Takes over the switched-off functions from the settings (runs per frame: a few short comparisons, no copy).
    pub fn sync_math_off(&mut self, names: &[String]) {
        self.set_math_off(OFF_NAMES.map(|name| names.iter().any(|n| n == name)));
    }

    /// A new choice from the menu, once, for the settings: it applies to every notebook and after a restart.
    pub fn take_math_off(&mut self) -> Option<Vec<String>> {
        std::mem::take(&mut self.math.off_changed).then(|| {
            OFF_NAMES
                .iter()
                .zip(self.math_off())
                .filter(|(_, off)| *off)
                .map(|(name, _)| name.to_string())
                .collect()
        })
    }

    pub fn sign_ink(&self) -> bool {
        self.math.sign_ink
    }

    pub fn set_sign_ink(&mut self, on: bool) {
        self.math.sign_ink = on;
    }

    /// The recognized sign as the user's own stroke, smoothed, with the pen as it is set.
    pub(super) fn smoothed_sign(&mut self, kind: &'static str) -> Element {
        let ink = self.shape_hold.settled_ink(
            self.live.as_deref().unwrap_or_default(),
            f64::from(self.zoom),
        );
        let mut extra = kritzl_core::model::Extra::default();
        if self.hl() {
            if self.marker_merge {
                kritzl_core::marker::set_merge(&mut extra, true);
            }
        } else if self.math_mode && self.pen_dash == 0 && kind.starts_with("ROOT") {
            // Like a root of math mode: it grows with the writing under it.
            math::set_mark(&mut extra, math::MarkKind::Root);
        }
        self.math.held_sign = Some(kind);
        Element::Stroke(kritzl_core::model::Stroke {
            id: String::new(),
            pen: self.pen_name().into(),
            c: self.color() as i32 as i64,
            w: self.width(),
            p: kritzl_core::math_symbols::smooth_sign(&ink, kind),
            d: (self.pen_dash != 0 && !self.hl()).then_some(self.pen_dash),
            extra,
        })
    }

    /// Does the resting stroke look like a fraction bar or an underline: level, of formula size, with writing right
    /// above or below? Looks at the page once per wait (`start`) and only for such a line.
    pub(super) fn held_line_by_writing(&mut self, start: u64) -> bool {
        use kritzl_core::shape_hold::MathRules;
        if let Some((at, known)) = self.math.line_by_writing
            && at == start
        {
            return known;
        }
        let zoom = f64::from(self.zoom);
        let line = pts_f32(
            &self
                .shape_hold
                .settled_ink(self.live.as_deref().unwrap_or_default(), zoom),
        );
        let found = math::straight_bar(&line).is_some_and(|[l, r, y]| {
            let length = f64::from(r - l) * zoom;
            if !(MathRules::LINE_MIN..MathRules::LINE_MIN_BY_WRITING).contains(&length) {
                return false;
            }
            let (l, r, y) = (f64::from(l), f64::from(r), f64::from(y));
            self.elements().iter().any(|e| {
                let Element::Stroke(o) = e else { return false };
                // The start of a stroke tells whether it can reach the line at all.
                let close =
                    |p: &[f64]| (p[0] - l).min(r - p[0]) > -WINDOW && (p[1] - y).abs() < WINDOW;
                math_ink(o)
                    && o.p.len() >= 3
                    && close(&o.p)
                    && math::line_by_writing(&line, &[Ink::new(&o.id, pts_f32(&o.p))])
            })
        });
        self.math.line_by_writing = Some((start, found));
        found
    }

    /// Takes over the taught examples from the settings text. Reads only when the text changed (cheap per frame).
    pub fn sync_templates(&mut self, text: &str) {
        if self.templates_src != text {
            self.templates_src = text.to_string();
            self.templates =
                std::sync::Arc::new(kritzl_core::stroke_template::TemplateSet::from_json(text));
        }
    }

    /// Does the stroke go through math mode? Then it has been taken over and the caller does nothing more.
    pub(super) fn try_math(&mut self, element: &Element) -> bool {
        let Element::Stroke(s) = element else {
            return false;
        };
        if !self.math_mode || !math_ink(s) || s.p.len() < 6 {
            return false;
        }
        let new = Ink::new(&s.id, pts_f32(&s.p));
        let (pad_l, pad_t, pad_r, pad_b) = (
            f64::from(new.l) - WINDOW,
            f64::from(new.t) - WINDOW,
            f64::from(new.r) + WINDOW,
            f64::from(new.b) + WINDOW,
        );
        // Filter by extent first, then copy: on full pages, otherwise every lift-off converted all
        // strokes of the page into new point lists.
        let near = |p: &[f64]| {
            let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for q in p.as_chunks::<3>().0 {
                l = l.min(q[0]);
                r = r.max(q[0]);
                t = t.min(q[1]);
                b = b.max(q[1]);
            }
            r >= pad_l && l <= pad_r && b >= pad_t && t <= pad_b
        };
        let mut ink: Vec<Ink> = self
            .elements()
            .iter()
            .filter_map(|e| match e {
                Element::Stroke(o) if math_ink(o) && o.p.len() >= 3 && near(&o.p) => Some(o),
                _ => None,
            })
            .map(|o| Ink::new(&o.id, pts_f32(&o.p)))
            .filter(|i| {
                f64::from(i.r) >= pad_l
                    && f64::from(i.l) <= pad_r
                    && f64::from(i.b) >= pad_t
                    && f64::from(i.t) <= pad_b
            })
            .collect();
        // Evaluation lines and brackets made by holding close a fraction too.
        let window = |i: &Ink| {
            f64::from(i.r) >= pad_l
                && f64::from(i.l) <= pad_r
                && f64::from(i.b) >= pad_t
                && f64::from(i.t) <= pad_b
        };
        ink.extend(self.elements().iter().filter_map(|e| match e {
            Element::Shape(sh) => math::upright_shape(sh).filter(window),
            _ => None,
        }));
        ink.push(new.clone());
        let session = math::session_of(self.elements());
        let (plan, note) = math::process_with(
            &new,
            &ink,
            &session.bars,
            &session.roots,
            &session.locked,
            &self.templates,
        );
        self.math.note = note;
        let Some(plan) = plan else {
            return false;
        };
        // Switched-off functions: the stroke stays ordinary writing.
        use math::CompareSign;
        let off = match plan.sign {
            CompareSign::Equals => self.math.no_equals,
            CompareSign::Compare => self.math.no_compare,
            CompareSign::Implies => self.math.no_implies,
            CompareSign::None => plan.outs.iter().any(|out| {
                (out.is_root && self.math.no_root)
                    || (out.is_stroke && !out.is_root && self.math.no_underline)
                    || (!out.is_root && !out.is_stroke && self.math.no_bar)
            }),
        };
        if off {
            return false;
        }
        self.apply_math_plan(s, plan);
        true
    }

    /// Menu on long press (or right-click) on "Mathe": switch functions on and off individually.
    pub(super) fn math_menu_items(&mut self, ui: &mut Ui, th: &Theme) {
        let before = self.math_off();
        ui.label(crate::i18n::t("Mathe-Modus: Das wird angepasst"));
        let (mut root, mut bar, mut under) = (
            !self.math.no_root,
            !self.math.no_bar,
            !self.math.no_underline,
        );
        ui.checkbox(&mut bar, crate::i18n::t("Bruchstriche"));
        ui.checkbox(&mut root, crate::i18n::t("Wurzeln"));
        ui.checkbox(&mut under, crate::i18n::t("Doppelte Unterstreichung"));
        self.math.no_root = !root;
        self.math.no_bar = !bar;
        self.math.no_underline = !under;
        ui.separator();
        let (mut eq, mut cmp, mut imp, mut br) = (
            !self.math.no_equals,
            !self.math.no_compare,
            !self.math.no_implies,
            !self.math.no_brackets,
        );
        ui.checkbox(&mut eq, crate::i18n::t("Gleich (=): zwei Striche untereinander"))
            .on_hover_text(crate::i18n::t("Zwei kurze Striche ohne Schrift darüber und darunter werden ein sauberes Gleichheitszeichen"));
        ui.checkbox(&mut cmp, crate::i18n::t("Grösser/Kleiner gleich (≥ ≤)"))
            .on_hover_text(crate::i18n::t(
                "Ein Winkel („>“ oder „<“) mit einem Strich darunter, in beliebiger Reihenfolge",
            ));
        ui.checkbox(&mut imp, crate::i18n::t("Gleichpfeil (⇒)"))
            .on_hover_text(crate::i18n::t(
                "Ein „>“ direkt hinter einem Gleichheitszeichen",
            ));
        ui.checkbox(&mut br, crate::i18n::t("Klammern (Zeichnen und Halten)"))
            .on_hover_text(crate::i18n::t(
                "Klammern, eckige und geschweifte Klammern, Betragsstriche per Halten erkennen",
            ));
        self.math.no_equals = !eq;
        self.math.no_compare = !cmp;
        self.math.no_implies = !imp;
        self.math.no_brackets = !br;
        self.math.off_changed |= self.math_off() != before;
        pointer::menu_separator(ui, th);
        pointer::menu_caption(ui, th, "Erkannte Mathezeichen");
        for (ink, label) in [(false, "Gedruckt"), (true, "Geglättete Handschrift")] {
            if pointer::menu_choice(
                ui,
                &mut self.text_icons,
                th,
                label,
                self.math.sign_ink == ink,
            )
            .clicked()
            {
                self.math.sign_ink = ink;
                self.math.sign_ink_changed = true;
            }
        }
        pointer::menu_separator(ui, th);
        if pointer::menu_row(
            ui,
            &mut self.text_icons,
            th,
            "mi_Edit",
            "Zeichen anlernen …",
            "",
            true,
        )
        .on_hover_text(crate::i18n::t(
            "Schreibe Wurzel, Summe oder Klammern ein paar Mal, damit die App deine Handschrift erkennt",
        ))
        .clicked()
        {
            self.open_teach();
            ui.close();
        }
    }

    fn apply_math_plan(&mut self, s: &kritzl_core::model::Stroke, plan: math::Plan) {
        use kritzl_core::model::{Shape, Stroke};
        self.snapshot();
        self.selection_scene = None;
        let root_drawn = plan.outs.iter().any(|out| out.is_root);
        // Pen, color and width from the replaced stroke, otherwise from the new one.
        let style_of = |elements: &[Element], id: &str| -> (String, i64, f64) {
            elements
                .iter()
                .find_map(|e| match e {
                    Element::Stroke(o) if o.id == id => Some((o.pen.clone(), o.c, o.w)),
                    _ => None,
                })
                .unwrap_or_else(|| (s.pen.clone(), s.c, s.w))
        };
        let mut remove: HashSet<String> = plan.remove.iter().cloned().collect();
        let mut added: Vec<Element> = Vec::new();
        if plan.keep_new {
            added.push(Element::Stroke(s.clone()));
        }
        for out in &plan.outs {
            let (pen, c, w) = match &out.replaces {
                Some(id) => {
                    remove.insert(id.clone());
                    style_of(self.elements(), id)
                }
                None => (s.pen.clone(), s.c, s.w),
            };
            self.next_id += 1;
            let id = format!("m{}-{}", now_ms(), self.next_id);
            if out.is_root || out.is_stroke {
                let p: Vec<f64> = out.pts.iter().map(|v| f64::from(*v)).collect();
                let mut extra = kritzl_core::model::Extra::default();
                math::set_mark(&mut extra, math::mark_of(out));
                added.push(Element::Stroke(Stroke {
                    id,
                    pen,
                    c,
                    w,
                    p,
                    d: None,
                    extra,
                }));
            } else {
                let p: Vec<f64> = out.pts.iter().map(|v| f64::from(*v)).collect();
                let mut extra = kritzl_core::model::Extra::default();
                math::set_mark(&mut extra, math::mark_of(out));
                added.push(Element::Shape(Shape {
                    id,
                    k: "LINE".into(),
                    pen,
                    c,
                    w,
                    p,
                    d: None,
                    f: None,
                    extra,
                }));
            }
        }
        if let Some(edge) = &mut self.endless_edge {
            added.iter().for_each(|e| edge.include_element(e));
        }
        let elements = self.elements_mut();
        elements.retain(|e| e.id().is_none_or(|id| !remove.contains(id)));
        elements.extend(added);
        let page = self.page_ref().id.clone();
        if let Some(preview) = self.strip_cache.get_mut(&page) {
            preview.invalidate();
        }
        self.strip_repaint = true;
        self.invalidate_shapes();
        self.dirty = true;
        if root_drawn {
            self.watch_sign("ROOT", &s.p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_demo_is_tidied_by_the_real_math_mode() {
        let (before, after) = super::math_demo();
        for e in after {
            let mark = match e {
                Element::Stroke(s) => kritzl_core::math_mode::mark_in(&s.extra),
                Element::Shape(s) => kritzl_core::math_mode::mark_in(&s.extra),
                _ => None,
            };
            eprintln!("{:?} {:?}", e.id(), mark);
        }
        let ids: Vec<&str> = after.iter().filter_map(|e| e.id()).collect();
        assert!(!ids.contains(&"bruch"), "hand bar replaced: {ids:?}");
        assert!(!ids.contains(&"wurzel"), "hand root replaced: {ids:?}");
        let marks: Vec<_> = after
            .iter()
            .filter_map(|e| match e {
                Element::Stroke(s) => kritzl_core::math_mode::mark_in(&s.extra),
                Element::Shape(s) => kritzl_core::math_mode::mark_in(&s.extra),
                _ => None,
            })
            .collect();
        assert!(
            marks.len() >= 6,
            "bar, equals, root, two underlines: {marks:?}"
        );
        assert!(after.len() < before.len() + 3);
    }

    fn editor() -> Editor {
        let mut ed = Editor::new(
            KritzlFile::new(
                serde_json::from_value(serde_json::json!({
                    "id": "m", "title": "M", "pages": [{"id": "p1", "w": 600, "h": 800, "tpl": "BLANK"}]
                }))
                .unwrap(),
            ),
            None,
        );
        ed.math_mode = true;
        ed
    }

    fn stroke(id: &str, pts: &[(f64, f64)]) -> Element {
        Element::Stroke(kritzl_core::model::Stroke {
            id: id.into(),
            pen: "BALLPOINT".into(),
            c: -16777216,
            w: 2.0,
            p: pts.iter().flat_map(|(x, y)| [*x, *y, 0.5]).collect(),
            d: None,
            extra: Default::default(),
        })
    }

    /// Digit as a zigzag in a frame.
    fn digit(id: &str, l: f64, t: f64, r: f64, b: f64) -> Element {
        let mut pts = Vec::new();
        let corners = [
            (l, t),
            (r, t + (b - t) / 3.0),
            (l, t + 2.0 * (b - t) / 3.0),
            (r, b),
        ];
        for w in corners.windows(2) {
            for k in 0..8 {
                let f = f64::from(k) / 8.0;
                pts.push((
                    w[0].0 + (w[1].0 - w[0].0) * f,
                    w[0].1 + (w[1].1 - w[0].1) * f,
                ));
            }
        }
        pts.push((r, b));
        stroke(id, &pts)
    }

    fn bar(id: &str, l: f64, r: f64, y: f64) -> Element {
        let pts: Vec<(f64, f64)> = (0..=40)
            .map(|k| {
                (
                    l + (r - l) * f64::from(k) / 40.0,
                    y + f64::from(k % 3) * 0.3,
                )
            })
            .collect();
        stroke(id, &pts)
    }

    /// The evaluation line may also have been made straight by holding: then it is a shape, not ink.
    #[test]
    fn a_held_evaluation_line_closes_the_fraction() {
        for held in [true, false] {
            let mut ed = editor();
            ed.append_element(digit("z", 100.0, 100.0, 118.0, 130.0));
            ed.append_element(digit("n", 100.0, 160.0, 118.0, 190.0));
            assert!(ed.try_math(&bar("b", 95.0, 125.0, 145.0)));
            if held {
                ed.append_element(
                    serde_json::from_value(serde_json::json!({
                        "t":"f","id":"wall","k":"LINE","pen":"BALLPOINT","c":-16777216,"w":1.0,
                        "p":[128.0, 90.0, 128.0, 205.0]
                    }))
                    .unwrap(),
                );
            }
            let foot = digit("foot", 131.0, 165.0, 143.0, 190.0);
            ed.append_element(foot.clone());
            let grew = ed.try_math(&foot);
            assert_eq!(grew, !held, "held {held}: {:?}", ed.math.note);
        }
    }

    #[test]
    fn a_fraction_bar_becomes_an_exact_line_in_one_undo_step() {
        let mut ed = editor();
        ed.append_element(digit("z1", 100.0, 100.0, 118.0, 130.0));
        ed.append_element(digit("z2", 124.0, 100.0, 142.0, 130.0));
        ed.append_element(digit("n1", 108.0, 160.0, 126.0, 190.0));
        let before = ed.elements().len();
        let b = bar("b", 80.0, 170.0, 145.0);
        assert!(ed.try_math(&b), "{:?}", ed.math.note);
        let lines: Vec<&Element> = ed
            .elements()
            .iter()
            .filter(|e| matches!(e, Element::Shape(s) if s.k == "LINE"))
            .collect();
        assert_eq!(lines.len(), 1);
        let Element::Shape(line) = lines[0] else {
            unreachable!()
        };
        assert_eq!(line.p[1], line.p[3], "exakt waagrecht");
        assert!(
            line.p[0] < 108.0 && line.p[2] > 142.0 && line.p[0] > 80.0,
            "{:?}",
            line.p
        );
        assert_eq!(
            ed.elements().len(),
            before + 1,
            "Zähler, Nenner und der neue Strich als Linie"
        );
        assert!(
            !ed.elements().iter().any(|e| e.id() == Some("b")),
            "der Handstrich ist ersetzt"
        );
        // One undo step restores the state before the stroke.
        ed.do_undo();
        assert_eq!(ed.elements().len(), before);
        assert!(!ed.elements().iter().any(|e| matches!(e, Element::Shape(_))));
    }

    #[test]
    fn later_solid_and_patterned_strokes_leave_the_previous_patterned_ink_intact() {
        for old_dash in 1..=3 {
            for new_dash in 0..=3 {
                let mut ed = editor();
                let mut first = bar("patterned", 100.0, 125.0, 100.0);
                if let Element::Stroke(stroke) = &mut first {
                    stroke.d = Some(old_dash);
                    stroke.c = 0xff2166c2_u32 as i32 as i64;
                }
                ed.append_element(first.clone());
                let mut later = bar("later", 101.0, 126.0, 108.0);
                if let Element::Stroke(stroke) = &mut later {
                    stroke.d = (new_dash != 0).then_some(new_dash);
                    stroke.c = 0xfff08d26_u32 as i32 as i64;
                }
                assert!(!ed.try_math(&later), "pattern {old_dash}, then {new_dash}");
                assert_eq!(ed.elements(), &[first]);
            }
        }

        // The same strokes, both solid, remain eligible for the equals-sign cleanup.
        let mut ed = editor();
        ed.append_element(bar("first", 100.0, 125.0, 100.0));
        assert!(ed.try_math(&bar("second", 101.0, 126.0, 108.0)));
    }

    #[test]
    fn patterned_strokes_keep_the_drawn_points_across_smoothing_and_math_settings() {
        let points: Vec<f64> = (0..12)
            .flat_map(|i| [f64::from(i) * 5.0, 120.0 + f64::from(i % 3), 0.5])
            .collect();
        for smoothing in [0u8, 33, 67, 100] {
            for dash in 1..=3 {
                for math_mode in [false, true] {
                    let mut ed = editor();
                    ed.pen_smooth = smoothing;
                    ed.math_mode = math_mode;
                    ed.pen_dash = dash;
                    ed.finish_live_stroke(
                        points.clone(),
                        kritzl_core::tip_gestures::TapResult::None,
                    );
                    let [Element::Stroke(saved)] = ed.elements() else {
                        panic!("one stroke expected");
                    };
                    assert_eq!(saved.d, Some(dash));
                    assert_eq!(saved.p, points);
                }
            }
        }
    }

    #[test]
    fn math_mode_off_or_highlighters_leave_strokes_alone() {
        let mut ed = editor();
        ed.append_element(digit("z1", 100.0, 100.0, 118.0, 130.0));
        ed.append_element(digit("n1", 100.0, 160.0, 118.0, 190.0));
        let b = bar("b", 80.0, 140.0, 145.0);
        ed.math_mode = false;
        assert!(!ed.try_math(&b));
        ed.math_mode = true;
        let Element::Stroke(mut hl) = b.clone() else {
            unreachable!()
        };
        hl.pen = "HIGHLIGHTER".into();
        assert!(!ed.try_math(&Element::Stroke(hl)));
        let dot = stroke("dot", &[(1.0, 1.0), (2.0, 2.0)]);
        assert!(!ed.try_math(&dot));
        assert!(
            ed.try_math(&b),
            "mit Mathe-Modus wird derselbe Strich zum Bruchstrich"
        );
    }

    #[test]
    fn two_short_lines_become_an_equals_sign_unless_switched_off() {
        let mut ed = editor();
        ed.math_mode = true;
        let first = bar("a", 100.0, 125.0, 100.0);
        ed.append_element(first);
        let second = bar("b", 101.0, 126.0, 108.0);
        ed.math.no_equals = true;
        assert!(!ed.try_math(&second), "aus: bleibt Schrift");
        ed.math.no_equals = false;
        assert!(ed.try_math(&second));
        let strokes = ed
            .elements()
            .iter()
            .filter(|e| matches!(e, Element::Stroke(_)))
            .count();
        assert_eq!(strokes, 2, "zwei saubere Striche");
        let ys: Vec<f64> = ed
            .elements()
            .iter()
            .filter_map(|e| match e {
                Element::Stroke(s) => Some(s.p[1]),
                _ => None,
            })
            .collect();
        assert!((ys[1] - ys[0]).abs() > 2.0, "Abstand bleibt");
    }

    #[test]
    fn single_math_functions_can_be_switched_off_from_the_menu() {
        let mut ed = editor();
        ed.append_element(digit("z1", 100.0, 100.0, 118.0, 130.0));
        ed.append_element(digit("n1", 100.0, 160.0, 118.0, 190.0));
        let b = bar("b", 80.0, 140.0, 145.0);
        ed.math_mode = true;
        ed.math.no_bar = true;
        assert!(!ed.try_math(&b), "Bruchstriche aus: Strich bleibt Schrift");
        ed.math.no_bar = false;
        assert!(ed.try_math(&b));
    }

    #[test]
    fn switched_off_math_functions_carry_over_to_the_next_notebook() {
        let mut ed = editor();
        ed.sync_math_off(&[]);
        assert_eq!(ed.take_math_off(), None, "nothing chosen, nothing to save");

        // Click the first checkbox of the real menu ("Bruchstriche").
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let th = Theme::LIGHT;
        let frame = |ed: &mut Editor, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| ed.math_menu_items(ui, &th));
            out.textures_delta.clear();
            out.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == crate::i18n::t("Bruchstriche") => {
                    Some(t.pos + t.galley.size() / 2.0)
                }
                _ => None,
            })
        };
        frame(&mut ed, vec![]);
        let pos = frame(&mut ed, vec![]).expect("checkbox");
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut ed, vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(&mut ed, vec![button(false)]);
        let saved = ed.take_math_off().expect("the choice goes to the settings");
        assert_eq!(saved, ["bar"]);
        assert_eq!(ed.take_math_off(), None, "saved once");

        // Another notebook is a new editor that reads the settings.
        let mut next = editor();
        next.append_element(digit("z1", 100.0, 100.0, 118.0, 130.0));
        next.append_element(digit("n1", 100.0, 160.0, 118.0, 190.0));
        next.math_mode = true;
        next.sync_math_off(&saved);
        let b = bar("b", 80.0, 140.0, 145.0);
        assert!(!next.try_math(&b), "still switched off");
        next.sync_math_off(&[]);
        assert!(next.try_math(&b));
    }

    #[test]
    fn writing_more_numerator_text_stretches_the_existing_bar() {
        let mut ed = editor();
        ed.append_element(digit("z1", 100.0, 100.0, 118.0, 130.0));
        ed.append_element(digit("n1", 100.0, 160.0, 118.0, 190.0));
        assert!(ed.try_math(&bar("b", 90.0, 128.0, 145.0)));
        let width = |ed: &Editor| match ed
            .elements()
            .iter()
            .find(|e| matches!(e, Element::Shape(_)))
        {
            Some(Element::Shape(s)) => s.p[2] - s.p[0],
            _ => 0.0,
        };
        let w0 = width(&ed);
        // Another digit to the right in the numerator: the bar is extended (a plan with `keep_new`).
        let more = digit("z2", 140.0, 100.0, 158.0, 130.0);
        ed.append_element(more.clone());
        assert!(ed.try_math(&more));
        assert!(width(&ed) > w0, "Strich länger: {} → {}", w0, width(&ed));
        assert!(
            ed.elements().iter().any(|e| e.id() == Some("z2")),
            "die Ziffer bleibt"
        );
        assert_eq!(
            ed.elements()
                .iter()
                .filter(|e| matches!(e, Element::Shape(_)))
                .count(),
            1
        );
    }

    #[test]
    fn adjusted_signs_keep_following_new_text_after_a_restart() {
        let mut ed = editor();
        ed.append_element(digit("z1", 100.0, 100.0, 118.0, 130.0));
        ed.append_element(digit("n1", 100.0, 160.0, 118.0, 190.0));
        assert!(ed.try_math(&bar("b", 90.0, 128.0, 145.0)));
        // "Restart": the same notebook is loaded into a new editor, without session state.
        let bytes = ed.file.write().unwrap();
        let mut again = Editor::new(KritzlFile::read(&bytes).unwrap(), None);
        again.math_mode = true;
        let width = |ed: &Editor| match ed
            .elements()
            .iter()
            .find(|e| matches!(e, Element::Shape(_)))
        {
            Some(Element::Shape(s)) => s.p[2] - s.p[0],
            _ => 0.0,
        };
        let w0 = width(&again);
        assert!(w0 > 0.0, "die Linie hat ihre Markierung behalten");
        let more = digit("z2", 140.0, 100.0, 158.0, 130.0);
        again.append_element(more.clone());
        assert!(again.try_math(&more));
        assert!(
            width(&again) > w0,
            "auch nach dem Neustart wächst der Strich mit"
        );
    }

    #[test]
    fn a_double_underline_stays_locked_after_a_restart() {
        let mut ed = editor();
        for i in 0..4 {
            ed.append_element(digit(
                &format!("w{i}"),
                100.0 + 34.0 * f64::from(i),
                100.0,
                120.0 + 34.0 * f64::from(i),
                130.0,
            ));
        }
        ed.append_element(bar("u1", 94.0, 240.0, 144.0));
        assert!(ed.try_math(&bar("u2", 98.0, 238.0, 154.0)));
        let locked = math::session_of(ed.elements()).locked.len();
        assert_eq!(locked, 2, "beide Linien sind gesperrt");
        let bytes = ed.file.write().unwrap();
        let again = Editor::new(KritzlFile::read(&bytes).unwrap(), None);
        assert_eq!(math::session_of(again.elements()).locked.len(), 2);
    }

    /// Taught examples reach the real pen-up path: a crooked root the rules refuse is cleaned only after the user
    /// taught it, and the examples travel through the settings text.
    #[test]
    fn a_taught_crooked_root_is_cleaned_in_the_editor() {
        use kritzl_core::stroke_template::{Sample, TemplateSet};
        let crooked = |id: &str, dy: f64, seed: u64| {
            hand(
                id,
                &[0.0, 3.0, 14.0, 40.0, 26.0, 0.0, 70.0, 0.0],
                100.0,
                dy,
                seed,
            )
        };
        let roots = |ed: &Editor| math::session_of(ed.elements()).roots.len();

        let mut ed = editor();
        assert!(
            !ed.try_math(&crooked("a", 300.0, 1)),
            "premise: untaught, the stroke stays ink"
        );
        assert_eq!(roots(&ed), 0);

        let mut set = TemplateSet::new();
        for (i, dy) in [100.0, 150.0, 200.0].into_iter().enumerate() {
            let Element::Stroke(s) = crooked("t", dy, 30 + i as u64) else {
                unreachable!()
            };
            assert!(set.add("ROOT", &Sample::from_xyp_f64(&s.p).unwrap(), false));
        }
        ed.sync_templates(&set.to_json());
        assert!(
            ed.try_math(&crooked("b", 300.0, 2)),
            "taught: the stroke becomes a root"
        );
        assert_eq!(roots(&ed), 1);
        // Same text again: nothing is read twice; a changed (emptied) text forgets the examples.
        let before = std::sync::Arc::as_ptr(&ed.templates);
        ed.sync_templates(&set.to_json());
        assert_eq!(std::sync::Arc::as_ptr(&ed.templates), before);
        ed.sync_templates("");
        assert!(ed.templates.is_empty());
    }

    #[test]
    fn undoing_a_recognized_root_teaches_a_counter_example() {
        use kritzl_core::stroke_template::{Sample, TemplateSet};
        let crooked = |id: &str, dy: f64, seed: u64| {
            hand(
                id,
                &[0.0, 3.0, 14.0, 40.0, 26.0, 0.0, 70.0, 0.0],
                100.0,
                dy,
                seed,
            )
        };
        let taught = || {
            let mut set = TemplateSet::new();
            for (i, dy) in [100.0, 150.0, 200.0].into_iter().enumerate() {
                let Element::Stroke(s) = crooked("t", dy, 30 + i as u64) else {
                    unreachable!()
                };
                set.add("ROOT", &Sample::from_xyp_f64(&s.p).unwrap(), false);
            }
            set.to_json()
        };

        // Undo right after the cleanup: the handwriting becomes a counter-example and is queued for the settings.
        let mut ed = editor();
        ed.sync_templates(&taught());
        assert!(ed.try_math(&crooked("b", 300.0, 2)));
        assert_eq!(ed.templates.negatives("ROOT"), 0);
        ed.do_undo();
        assert_eq!(ed.templates.negatives("ROOT"), 1);
        let json = ed
            .templates_pending
            .take()
            .expect("queued for the settings");
        assert_eq!(
            kritzl_core::stroke_template::TemplateSet::from_json(&json).negatives("ROOT"),
            1
        );
        // Undoing again learns nothing more.
        ed.do_undo();
        assert_eq!(ed.templates.negatives("ROOT"), 1);

        // Something else happened in between: the undo is no verdict on the recognition.
        let mut ed = editor();
        ed.sync_templates(&taught());
        assert!(ed.try_math(&crooked("c", 300.0, 3)));
        ed.snapshot();
        ed.do_undo();
        assert_eq!(ed.templates.negatives("ROOT"), 0);
        assert!(ed.templates_pending.is_none());
    }

    /// Hand stroke along pixel points (5 mm squares = 47 px = 14.2 points), with slight jitter.
    fn hand(id: &str, px: &[f64], dx: f64, dy: f64, seed: u64) -> Element {
        let u = 14.2 / 47.0;
        let mut state = seed;
        let mut rnd = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 33) as f64) / f64::from(1u32 << 31) - 0.5
        };
        let mut pts = Vec::new();
        for w in px.windows(4).step_by(2) {
            let (x0, y0, x1, y1) = (w[0] * u, w[1] * u, w[2] * u, w[3] * u);
            let n = 2.max(((x1 - x0).hypot(y1 - y0) / 0.8) as usize);
            for j in 0..n {
                let f = j as f64 / n as f64;
                pts.push((
                    dx + x0 + (x1 - x0) * f + rnd() * 0.25,
                    dy + y0 + (y1 - y0) * f + rnd() * 0.25,
                ));
            }
        }
        pts.push((dx + px[px.len() - 2] * u, dy + px[px.len() - 1] * u));
        stroke(id, &pts)
    }

    fn label(id: &str, text: &str, x: f64, y: f64, size: f64) -> Element {
        serde_json::from_value(serde_json::json!({
            "t": "x", "id": id, "text": text, "x": x, "y": y, "size": size, "c": -14935012
        }))
        .unwrap()
    }

    /// Example notebook `claude/beispiele/mathe-modus/Beispiel Mathe-Modus.kritzel`: page 1 with raw hand strokes to
    /// try out, page 2 with the result the core makes of them.
    /// Generate: `cargo test -p kritzl-desktop --lib example_notebook_math -- --ignored`.
    #[test]
    #[ignore = "schreibt das Beispielheft ins Repository"]
    fn example_notebook_math() {
        let content = |ed: &mut Editor, dx: f64| {
            ed.append_element(digit("z1", dx, 200.0, dx + 18.0, 230.0));
            ed.append_element(digit("z2", dx + 24.0, 200.0, dx + 42.0, 230.0));
            ed.append_element(digit("n1", dx + 12.0, 262.0, dx + 30.0, 292.0));
        };
        let root_px = [
            463., 138., 490., 132., 485., 157., 500., 105., 512., 106., 570., 110., 567., 130.,
        ];
        let mut pages: Vec<(String, Vec<Element>)> = Vec::new();
        for (page, after) in [("p1", false), ("p2", true)] {
            let mut ed = editor();
            ed.math_mode = after;
            ed.elements_mut().push(label(
                &format!("{page}-t"),
                if after {
                    "Mathe-Modus: so sieht es aus, nachdem der Strich gesetzt wurde"
                } else {
                    "Mathe-Modus ausprobieren: Schalter in der Werkzeugzeile (Wurzelzeichen), dann die Striche selbst zeichnen"
                },
                40.0,
                40.0,
                16.0,
            ));
            ed.elements_mut().push(label(
                &format!("{page}-h"),
                "Bruchstrich: wird waagrecht und so lang wie Zähler/Nenner",
                40.0,
                150.0,
                12.0,
            ));
            ed.elements_mut().push(label(
                &format!("{page}-w"),
                "Wurzel: der eigene Strich wird sauber ausgerichtet",
                40.0,
                360.0,
                12.0,
            ));
            ed.elements_mut().push(label(
                &format!("{page}-u"),
                "Doppelte Unterstreichung: zwei parallele Linien",
                40.0,
                520.0,
                12.0,
            ));
            content(&mut ed, 100.0);
            let b = bar(&format!("{page}-bar"), 78.0, 168.0, 246.0);
            let sign = hand(&format!("{page}-sign"), &root_px, -30.0, 400.0, 11);
            let ziffer = digit(&format!("{page}-w1"), 127.0, 435.5, 137.0, 447.0);
            let word: Vec<Element> = (0..4)
                .map(|i| {
                    digit(
                        &format!("{page}-u{i}"),
                        100.0 + 34.0 * f64::from(i),
                        560.0,
                        120.0 + 34.0 * f64::from(i),
                        590.0,
                    )
                })
                .collect();
            let (l1, l2) = (
                bar(&format!("{page}-l1"), 94.0, 240.0, 604.0),
                bar(&format!("{page}-l2"), 98.0, 238.0, 614.0),
            );
            let mut strokes = vec![b, ziffer, sign];
            strokes.extend(word);
            strokes.extend([l1, l2]);
            for st in strokes {
                // As when writing: math mode first, otherwise the hand stroke stays.
                if !(after && ed.try_math(&st)) {
                    ed.append_element(st);
                }
            }
            pages.push((page.to_string(), ed.elements().to_vec()));
        }
        let meta: kritzl_core::model::DocMeta = serde_json::from_value(serde_json::json!({
            "id": "beispielmathe", "title": "Beispiel Mathe-Modus", "created": 1, "modified": 1,
            "pages": [
                {"id": "p1", "w": 595, "h": 842, "tpl": "BLANK"},
                {"id": "p2", "w": 595, "h": 842, "tpl": "BLANK"}
            ]
        }))
        .unwrap();
        let mut file = KritzlFile::new(meta);
        for (id, elements) in pages {
            file.pages.get_mut(&id).unwrap().elements = elements;
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../claude/beispiele/mathe-modus");
        std::fs::create_dir_all(&dir).unwrap();
        crate::host::save_notebook(&file, &dir.join("Beispiel Mathe-Modus.kritzel")).unwrap();
        // Check: page 2 contains adjusted elements (lines), page 1 does not.
        let shapes = |id: &str| {
            file.pages[id]
                .elements
                .iter()
                .filter(|e| matches!(e, Element::Shape(_)))
                .count()
        };
        assert_eq!((shapes("p1"), shapes("p2") >= 1), (0, true));
    }

    /// Straight segments as a hand stroke (slight jitter), page points.
    fn segments(id: &str, pts: &[(f64, f64)]) -> Element {
        let mut out: Vec<(f64, f64)> = Vec::new();
        for w in pts.windows(2) {
            for j in 0..10 {
                let f = f64::from(j) / 10.0;
                out.push((
                    w[0].0 + (w[1].0 - w[0].0) * f,
                    w[0].1 + (w[1].1 - w[0].1) * f + 0.15 * f64::from(j % 3 - 1),
                ));
            }
        }
        out.push(*pts.last().unwrap());
        stroke(id, &out)
    }

    /// Example notebook `claude/beispiele/mathe-modus/Beispiel Mathe-Zeichen.kritzel`: page 1 with raw strokes for
    /// =, ≥, ≤ and ⇒ (to write over), page 2 with the result, page 3 with the Gaussian complex plane (y axis with j)
    /// and a straight line to grab in the diagram menu "Ziehen" (drag; shows the angle).
    /// Generate: `cargo test -p kritzl-desktop --lib example_notebook_math_signs -- --ignored`.
    #[test]
    #[ignore = "schreibt das Beispielheft ins Repository"]
    fn example_notebook_math_signs() {
        let mut pages: Vec<(String, Vec<Element>)> = Vec::new();
        for (page, after) in [("p1", false), ("p2", true)] {
            let mut ed = editor();
            ed.math_mode = after;
            ed.elements_mut().push(label(
                &format!("{page}-t"),
                if after {
                    "Vergleichszeichen: so sieht es aus, nachdem die Striche gesetzt wurden"
                } else {
                    "Vergleichszeichen ausprobieren: Mathe-Modus einschalten, dann die Striche selbst zeichnen"
                },
                40.0,
                40.0,
                16.0,
            ));
            let notes = [
                (
                    110.0,
                    "Gleich: zwei kurze Striche untereinander (dürfen schief sein)",
                ),
                (
                    230.0,
                    "Grösser gleich: > mit einem Strich darunter, in beliebiger Reihenfolge",
                ),
                (350.0, "Kleiner gleich: < mit einem Strich darunter"),
                (
                    470.0,
                    "Gleichpfeil: ein > direkt hinter dem Gleichheitszeichen",
                ),
            ];
            for (i, (y, text)) in notes.iter().enumerate() {
                ed.elements_mut()
                    .push(label(&format!("{page}-n{i}"), text, 40.0, *y, 12.0));
            }
            let strokes = vec![
                segments(
                    &format!("{page}-e1"),
                    &[(100.0, 150.0), (112.0, 149.0), (126.0, 147.5)],
                ),
                segments(
                    &format!("{page}-e2"),
                    &[(101.0, 158.0), (113.0, 158.5), (127.0, 159.5)],
                ),
                segments(
                    &format!("{page}-g1"),
                    &[(100.0, 270.0), (112.0, 280.0), (101.0, 291.0)],
                ),
                segments(
                    &format!("{page}-g2"),
                    &[(97.0, 297.0), (106.0, 296.5), (114.0, 297.5)],
                ),
                segments(
                    &format!("{page}-k1"),
                    &[(112.0, 390.0), (100.0, 400.0), (111.0, 411.0)],
                ),
                segments(
                    &format!("{page}-k2"),
                    &[(96.0, 417.0), (105.0, 416.5), (114.0, 416.0)],
                ),
                segments(&format!("{page}-p1"), &[(100.0, 512.0), (126.0, 512.0)]),
                segments(&format!("{page}-p2"), &[(100.0, 520.0), (126.0, 520.5)]),
                segments(
                    &format!("{page}-p3"),
                    &[(130.0, 505.0), (141.0, 515.0), (129.0, 527.0)],
                ),
            ];
            for st in strokes {
                if !(after && ed.try_math(&st)) {
                    ed.append_element(st);
                }
            }
            pages.push((page.to_string(), ed.elements().to_vec()));
        }
        // Page 3: Gaussian complex plane with a straight line.
        let mut ed = editor();
        ed.elements_mut().push(label(
            "p3-t",
            "Gaußsche Zahlenebene: Diagramm-Menü › Ziehen, die Gerade anfassen: unten stehen Wert und Winkel",
            40.0,
            40.0,
            14.0,
        ));
        let mut spec = serde_json::Map::new();
        kritzl_core::diagram::Spec::gauss_plane().write_into(&mut spec);
        ed.append_element(Element::Diagram(kritzl_core::model::Diagram {
            id: "p3-d".into(),
            x: 60.0,
            y: 100.0,
            w: 460.0,
            h: 400.0,
            rot: None,
            s: spec,
            extra: Default::default(),
        }));
        ed.append_element(segments(
            "p3-g",
            &[(180.0, 400.0), (300.0, 330.0), (420.0, 260.0)],
        ));
        pages.push(("p3".to_string(), ed.elements().to_vec()));
        let meta: kritzl_core::model::DocMeta = serde_json::from_value(serde_json::json!({
            "id": "beispielmathezeichen", "title": "Beispiel Mathe-Zeichen", "created": 1, "modified": 1,
            "pages": [
                {"id": "p1", "w": 595, "h": 842, "tpl": "BLANK"},
                {"id": "p2", "w": 595, "h": 842, "tpl": "BLANK"},
                {"id": "p3", "w": 595, "h": 842, "tpl": "BLANK"}
            ]
        }))
        .unwrap();
        let mut file = KritzlFile::new(meta);
        for (id, elements) in pages {
            file.pages.get_mut(&id).unwrap().elements = elements;
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../claude/beispiele/mathe-modus");
        std::fs::create_dir_all(&dir).unwrap();
        crate::host::save_notebook(&file, &dir.join("Beispiel Mathe-Zeichen.kritzel")).unwrap();
        // Page 2: at least the four signs are set (locked strokes with a mark).
        let locked = file.pages["p2"]
            .elements
            .iter()
            .filter(|e| matches!(e, Element::Stroke(s) if s.extra.contains_key("math")))
            .count();
        assert!(
            locked >= 8,
            "Gleich, ≥, ≤ und ⇒ sind gesetzt: {locked} gesperrte Striche"
        );
    }

    /// Example notebook: small shapes to move, printed and smoothed math signs, lines to hold in math mode.
    #[test]
    #[ignore]
    fn example_notebook_small_shapes_and_signs() {
        let meta: kritzl_core::DocMeta = serde_json::from_value(serde_json::json!({
            "id": "example-small-shapes-signs", "title": "Beispiel Kleine Formen und Mathezeichen", "pages": [
                {"id": "p1", "w": 595, "h": 842, "tpl": "BLANK"}
            ]
        }))
        .unwrap();
        let mut ed = Editor::new(KritzlFile::new(meta), None);
        let mut add = |value: serde_json::Value| {
            ed.elements_mut()
                .push(serde_json::from_value(value).unwrap());
        };
        for (i, (y, size, text)) in [
            (40.0, 18.0, "1. Kleine Formen verschieben"),
            (
                70.0,
                12.0,
                "Form auswählen und ziehen: Sie wandert. Die Griffe an den Ecken stehen ausserhalb.",
            ),
            (200.0, 18.0, "2. Mathezeichen in deiner Handschrift"),
            (
                230.0,
                12.0,
                "Links gezeichnet, in der Mitte gedruckt, rechts geglättet. Zeichne ein Zeichen nach und halte am Ende.",
            ),
            (
                248.0,
                12.0,
                "Umschalten: Mathe-Knopf lange drücken › Erkannte Mathezeichen.",
            ),
            (560.0, 18.0, "3. Gerade Striche im Mathe-Modus"),
            (
                590.0,
                12.0,
                "Zieh einen Strich nach und halte am Ende: Er wird gerade. Direkt unter Schrift bleibt er Tinte.",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            add(
                serde_json::json!({"t":"x","id":format!("t{i}"),"x":48,"y":y,"size":size,"c":-16777216,"text":text}),
            );
        }
        for (i, (k, p)) in [
            ("RECT", vec![80.0, 120.0, 100.0, 140.0]),
            ("ELLIPSE", vec![170.0, 130.0, 182.0, 130.0, 170.0, 142.0]),
            ("LINE", vec![240.0, 130.0, 262.0, 130.0]),
            ("ARROW", vec![320.0, 138.0, 342.0, 122.0]),
        ]
        .into_iter()
        .enumerate()
        {
            add(
                serde_json::json!({"t":"f","id":format!("small{i}"),"k":k,"pen":"BALLPOINT","c":-14265912,"w":2,"p":p}),
            );
        }
        let arc: Vec<[f64; 2]> = (0..=24)
            .map(|i| {
                let a = f64::from(i) / 24.0 * std::f64::consts::PI;
                [14.0 - 14.0 * a.sin(), 35.0 - 35.0 * a.cos()]
            })
            .collect();
        let rows = [
            arc,
            vec![[15.0, 1.0], [0.0, 0.0], [1.0, 70.0], [16.0, 68.0]],
            vec![
                [50.0, 0.0],
                [0.0, 1.0],
                [30.0, 32.0],
                [1.0, 64.0],
                [52.0, 65.0],
            ],
        ];
        for (row, corners) in rows.iter().enumerate() {
            let y = 280.0 + 88.0 * row as f64;
            let mut hand = Vec::new();
            for pair in corners.windows(2) {
                let steps = if corners.len() > 10 { 2 } else { 14 };
                for k in 0..steps {
                    let t = f64::from(k) / f64::from(steps);
                    let shake = [0.7, -0.5, 0.3, -0.8, 0.5][hand.len() / 3 % 5];
                    hand.extend([
                        90.0 + pair[0][0] + (pair[1][0] - pair[0][0]) * t + shake,
                        y + pair[0][1] + (pair[1][1] - pair[0][1]) * t - 0.6 * shake,
                        0.5,
                    ]);
                }
            }
            let end = corners[corners.len() - 1];
            hand.extend([90.0 + end[0], y + end[1], 0.5]);
            let sign = kritzl_core::math_symbols::recognize_math(&hand).expect("a sign");
            let moved = |p: &[f64], step: usize, dx: f64| -> Vec<f64> {
                (p.iter().enumerate())
                    .map(|(i, v)| if i % step == 0 { v + dx } else { *v })
                    .collect()
            };
            let even = kritzl_core::math_symbols::smooth_sign(&hand, sign.kind);
            for (name, p) in [("hand", hand.clone()), ("even", moved(&even, 3, 300.0))] {
                add(
                    serde_json::json!({"t":"s","id":format!("{name}{row}"),"pen":"BALLPOINT","c":-14265912,"w":2,"p":p}),
                );
            }
            add(
                serde_json::json!({"t":"f","id":format!("print{row}"),"k":sign.kind,"pen":"BALLPOINT","c":-14265912,"w":2,"p":moved(&sign.points, 2, 150.0)}),
            );
        }
        for (i, width) in [90.0, 130.0].into_iter().enumerate() {
            let p: Vec<f64> = (0..=12)
                .flat_map(|k| {
                    let t = f64::from(k) / 12.0;
                    [
                        80.0 + 220.0 * i as f64 + width * t,
                        660.0 + 1.5 * (9.0 * t).sin(),
                        0.5,
                    ]
                })
                .collect();
            add(
                serde_json::json!({"t":"s","id":format!("line{i}"),"pen":"BALLPOINT","c":-14265912,"w":2,"p":p}),
            );
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../claude/beispiele/kleine-formen-mathezeichen");
        std::fs::create_dir_all(&dir).unwrap();
        crate::host::save_notebook(
            &ed.file,
            &dir.join("Beispiel Kleine Formen und Mathezeichen.kritzel"),
        )
        .unwrap();
    }
}
