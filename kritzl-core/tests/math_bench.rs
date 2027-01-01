//! Bench for math mode: writes whole calculations stroke by stroke in many different hands, sends every stroke
//! through the same steps as the editor and counts whether the right signs, and only those, come out.
//!
//! `cargo test -p kritzl-core --test math_bench -- --nocapture` prints the table (hits per calculation and hand).
//! `KRITZL_MATH_SHOW="1/2 = 3"` prints what went wrong for one calculation. The hands are generated, not recorded:
//! the bench finds confused rules and guards against setbacks, it does not replace trying it with a pen.

use kritzl_core::math_mode::{self as math, CompareSign, Ink};
use kritzl_core::model::{Element, Extra, Shape, Stroke};
use std::collections::{BTreeMap, HashSet};

type P = [f32; 2];

// ---------- Hands ----------

struct Rnd(u64);
impl Rnd {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
    /// Evenly spread in `-by..by`.
    fn off(&mut self, by: f32) -> f32 {
        (self.unit() * 2.0 - 1.0) * by
    }
    fn within(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// One writer: height of a digit in page points and how far the hand strays (0 = print, 1 = hasty).
struct Hand {
    size: f32,
    mess: f32,
    slant: f32,
    /// Usual slope of horizontal strokes.
    rise: f32,
    /// Distance between two pen samples.
    step: f32,
    rnd: Rnd,
}

impl Hand {
    fn new(seed: u64, mess: f32) -> Hand {
        let mut rnd = Rnd(seed.wrapping_mul(7919) + (mess * 1000.0) as u64);
        Hand {
            size: rnd.within(7.0, 17.0),
            mess,
            slant: rnd.within(-0.1, 0.3) * mess,
            rise: rnd.off(0.09) * mess,
            step: rnd.within(0.4, 2.0),
            rnd,
        }
    }

    /// The stroke through `pts` (page points) as this hand writes it.
    fn write(&mut self, id: String, pts: &[P], round: bool) -> Stroke {
        let (s, m) = (self.size, self.mess);
        let base = pts.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        let flat = pts.iter().all(|p| (p[1] - base).abs() < 0.12 * s);
        let x0 = pts[0][0];
        let (dx, dy) = (self.rnd.off(0.05 * m * s), self.rnd.off(0.05 * m * s));
        let rise = self.rise + self.rnd.off(0.05 * m);
        let nodes: Vec<P> = pts
            .iter()
            .map(|p| {
                let lean = if flat {
                    0.0
                } else {
                    (base - p[1]) * self.slant
                };
                [
                    p[0] + dx + lean + self.rnd.off(0.06 * m * s),
                    p[1] + dy + (p[0] - x0) * rise + self.rnd.off(0.05 * m * s),
                ]
            })
            .collect();
        let mut fine: Vec<P> = Vec::new();
        let bow = self.rnd.off(0.035 * m);
        for i in 0..nodes.len() - 1 {
            let (a, b) = (nodes[i], nodes[i + 1]);
            let before = nodes[i.saturating_sub(1)];
            let after = nodes[(i + 2).min(nodes.len() - 1)];
            for k in 0..24 {
                let t = k as f32 / 24.0;
                fine.push(if round {
                    [0, 1].map(|c| {
                        let (m0, m1) = ((b[c] - before[c]) / 2.0, (after[c] - a[c]) / 2.0);
                        let (t2, t3) = (t * t, t * t * t);
                        a[c] * (2.0 * t3 - 3.0 * t2 + 1.0)
                            + m0 * (t3 - 2.0 * t2 + t)
                            + b[c] * (3.0 * t2 - 2.0 * t3)
                            + m1 * (t3 - t2)
                    })
                } else {
                    let arc = 4.0 * bow * t * (1.0 - t);
                    [
                        a[0] + (b[0] - a[0]) * t - (b[1] - a[1]) * arc,
                        a[1] + (b[1] - a[1]) * t + (b[0] - a[0]) * arc,
                    ]
                });
            }
        }
        fine.push(nodes[nodes.len() - 1]);
        // A fast hand rounds its corners.
        for _ in 0..(m * 2.5) as usize {
            let old = fine.clone();
            let reach = 2;
            for i in reach..fine.len() - reach {
                fine[i] = [0, 1].map(|c| (old[i - reach][c] + old[i][c] + old[i + reach][c]) / 3.0);
            }
        }
        let mut p = Vec::new();
        let mut last = fine[0];
        let n = fine.len();
        for (i, q) in fine.iter().enumerate() {
            if i > 0 && i < n - 1 && (q[0] - last[0]).hypot(q[1] - last[1]) < self.step {
                continue;
            }
            last = *q;
            let shake = 0.12 * m;
            p.extend([
                f64::from(q[0] + self.rnd.off(shake)),
                f64::from(q[1] + self.rnd.off(shake)),
                0.5,
            ]);
        }
        Stroke {
            id,
            pen: "BALLPOINT".into(),
            c: -16777216,
            w: 1.4,
            p,
            d: None,
            extra: Extra::default(),
        }
    }
}

// ---------- Signs ----------

/// Strokes of a sign in a box of height 1 (y down, 1 = base line), its width, and whether each stroke is round.
fn glyph(c: char) -> (f32, Vec<(bool, Vec<P>)>) {
    let l = |p: &[P]| (false, p.to_vec());
    let r = |p: &[P]| (true, p.to_vec());
    match c {
        '0' => (
            0.6,
            vec![r(&[
                [0.35, 0.0],
                [0.03, 0.3],
                [0.08, 0.8],
                [0.35, 1.0],
                [0.58, 0.6],
                [0.5, 0.15],
                [0.33, 0.0],
            ])],
        ),
        '1' => (0.35, vec![l(&[[0.0, 0.3], [0.3, 0.0], [0.3, 1.0]])]),
        '2' => (
            0.6,
            vec![r(&[
                [0.03, 0.22],
                [0.3, 0.0],
                [0.55, 0.25],
                [0.3, 0.65],
                [0.0, 1.0],
                [0.3, 0.97],
                [0.6, 1.0],
            ])],
        ),
        '3' => (
            0.55,
            vec![r(&[
                [0.03, 0.1],
                [0.35, 0.0],
                [0.5, 0.22],
                [0.2, 0.46],
                [0.52, 0.7],
                [0.3, 1.0],
                [0.0, 0.88],
            ])],
        ),
        '4' => (
            0.6,
            vec![
                l(&[[0.35, 0.0], [0.0, 0.65], [0.6, 0.65]]),
                l(&[[0.42, 0.35], [0.4, 1.0]]),
            ],
        ),
        '5' => (
            0.55,
            vec![
                r(&[
                    [0.1, 0.02],
                    [0.05, 0.42],
                    [0.35, 0.4],
                    [0.53, 0.7],
                    [0.3, 1.0],
                    [0.0, 0.9],
                ]),
                l(&[[0.1, 0.02], [0.52, 0.0]]),
            ],
        ),
        '6' => (
            0.55,
            vec![r(&[
                [0.45, 0.0],
                [0.1, 0.4],
                [0.05, 0.8],
                [0.3, 1.0],
                [0.53, 0.75],
                [0.3, 0.52],
                [0.06, 0.75],
            ])],
        ),
        '7' => (0.55, vec![l(&[[0.0, 0.03], [0.55, 0.0], [0.15, 1.0]])]),
        // "7" with a cross bar, as written in Switzerland and Germany.
        '\u{37e}' => (
            0.55,
            vec![
                l(&[[0.0, 0.03], [0.55, 0.0], [0.15, 1.0]]),
                l(&[[0.08, 0.5], [0.52, 0.48]]),
            ],
        ),
        '8' => (
            0.55,
            vec![r(&[
                [0.5, 0.12],
                [0.25, 0.0],
                [0.06, 0.22],
                [0.48, 0.7],
                [0.27, 1.0],
                [0.04, 0.75],
                [0.45, 0.28],
                [0.48, 0.1],
            ])],
        ),
        '9' => (
            0.55,
            vec![r(&[
                [0.5, 0.2],
                [0.25, 0.0],
                [0.03, 0.25],
                [0.25, 0.48],
                [0.5, 0.2],
                [0.48, 0.7],
                [0.3, 1.0],
            ])],
        ),
        // "1" with a long flag and a foot far to the left: almost a ">".
        '¹' => (0.42, vec![l(&[[0.0, 0.32], [0.4, 0.08], [0.1, 1.0]])]),
        // "7" leaning so far that it is almost a ">".
        '⁷' => (0.55, vec![l(&[[0.02, 0.0], [0.55, 0.08], [0.0, 1.0]])]),
        'c' => (
            0.47,
            vec![r(&[
                [0.45, 0.56],
                [0.2, 0.46],
                [0.02, 0.73],
                [0.18, 0.99],
                [0.47, 0.93],
            ])],
        ),
        'x' => (
            0.5,
            vec![l(&[[0.0, 0.45], [0.5, 1.0]]), l(&[[0.5, 0.45], [0.0, 1.0]])],
        ),
        'y' => (
            0.5,
            vec![
                l(&[[0.0, 0.45], [0.25, 0.9]]),
                l(&[[0.5, 0.45], [0.1, 1.4]]),
            ],
        ),
        'a' => (
            0.5,
            vec![r(&[
                [0.45, 0.5],
                [0.15, 0.48],
                [0.03, 0.8],
                [0.25, 1.0],
                [0.44, 0.6],
                [0.44, 0.9],
                [0.55, 1.0],
            ])],
        ),
        'b' => (
            0.45,
            vec![r(&[
                [0.05, 0.0],
                [0.05, 0.95],
                [0.3, 1.0],
                [0.44, 0.75],
                [0.25, 0.52],
                [0.06, 0.7],
            ])],
        ),
        'v' => (0.45, vec![l(&[[0.0, 0.45], [0.2, 1.0], [0.45, 0.42]])]),
        'n' => (
            0.5,
            vec![r(&[
                [0.0, 0.5],
                [0.03, 1.0],
                [0.1, 0.6],
                [0.3, 0.47],
                [0.42, 0.65],
                [0.45, 1.0],
            ])],
        ),
        'z' => (
            0.5,
            vec![l(&[[0.0, 0.47], [0.48, 0.45], [0.0, 1.0], [0.5, 1.0]])],
        ),
        't' => (
            0.4,
            vec![
                r(&[[0.2, 0.1], [0.18, 0.8], [0.4, 0.97]]),
                l(&[[0.0, 0.4], [0.4, 0.38]]),
            ],
        ),
        'i' => (
            0.15,
            vec![
                l(&[[0.07, 0.5], [0.07, 1.0]]),
                l(&[[0.06, 0.25], [0.09, 0.28]]),
            ],
        ),
        'j' => (
            0.25,
            vec![
                r(&[[0.2, 0.5], [0.2, 1.1], [0.0, 1.35]]),
                l(&[[0.19, 0.25], [0.22, 0.28]]),
            ],
        ),
        'π' => (
            0.6,
            vec![
                l(&[[0.0, 0.5], [0.6, 0.47]]),
                l(&[[0.17, 0.5], [0.12, 1.0]]),
                l(&[[0.43, 0.5], [0.45, 1.0]]),
            ],
        ),
        'E' => (
            0.5,
            vec![
                l(&[[0.02, 0.0], [0.0, 1.0]]),
                l(&[[0.0, 0.0], [0.5, 0.0]]),
                l(&[[0.0, 0.5], [0.42, 0.48]]),
                l(&[[0.0, 1.0], [0.5, 1.0]]),
            ],
        ),
        'F' => (
            0.5,
            vec![
                l(&[[0.02, 0.0], [0.0, 1.0]]),
                l(&[[0.0, 0.0], [0.5, 0.0]]),
                l(&[[0.0, 0.5], [0.42, 0.48]]),
            ],
        ),
        'T' => (
            0.6,
            vec![l(&[[0.0, 0.0], [0.6, 0.0]]), l(&[[0.3, 0.0], [0.3, 1.0]])],
        ),
        'H' => (
            0.55,
            vec![
                l(&[[0.0, 0.0], [0.0, 1.0]]),
                l(&[[0.55, 0.0], [0.55, 1.0]]),
                l(&[[0.0, 0.5], [0.55, 0.5]]),
            ],
        ),
        'I' => (
            0.4,
            vec![
                l(&[[0.2, 0.0], [0.2, 1.0]]),
                l(&[[0.0, 0.0], [0.4, 0.0]]),
                l(&[[0.0, 1.0], [0.4, 1.0]]),
            ],
        ),
        'V' => (0.6, vec![l(&[[0.0, 0.0], [0.28, 1.0], [0.6, 0.0]])]),
        'M' => (
            0.7,
            vec![l(&[
                [0.0, 1.0],
                [0.08, 0.0],
                [0.35, 0.7],
                [0.62, 0.0],
                [0.7, 1.0],
            ])],
        ),
        'N' => (
            0.6,
            vec![l(&[[0.0, 1.0], [0.02, 0.0], [0.55, 1.0], [0.58, 0.0]])],
        ),
        'W' => (
            0.8,
            vec![l(&[
                [0.0, 0.0],
                [0.2, 1.0],
                [0.4, 0.3],
                [0.6, 1.0],
                [0.8, 0.0],
            ])],
        ),
        'u' => (
            0.5,
            vec![r(&[
                [0.0, 0.48],
                [0.03, 0.85],
                [0.2, 1.0],
                [0.42, 0.8],
                [0.45, 0.48],
                [0.45, 0.9],
                [0.55, 1.0],
            ])],
        ),
        'r' => (
            0.35,
            vec![r(&[[0.0, 0.5], [0.03, 1.0], [0.08, 0.65], [0.35, 0.48]])],
        ),
        // Tick
        '✓' => (0.6, vec![l(&[[0.0, 0.6], [0.2, 1.0], [0.6, 0.0]])]),
        '+' => (
            0.55,
            vec![
                l(&[[0.0, 0.6], [0.55, 0.6]]),
                l(&[[0.27, 0.32], [0.27, 0.88]]),
            ],
        ),
        '-' => (0.55, vec![l(&[[0.0, 0.6], [0.55, 0.6]])]),
        '=' => (
            0.65,
            vec![
                l(&[[0.0, 0.48], [0.62, 0.48]]),
                l(&[[0.02, 0.75], [0.65, 0.75]]),
            ],
        ),
        '·' => (0.1, vec![l(&[[0.03, 0.6], [0.07, 0.63]])]),
        ',' => (0.1, vec![l(&[[0.08, 0.93], [0.0, 1.15]])]),
        ':' => (
            0.1,
            vec![
                l(&[[0.03, 0.5], [0.07, 0.53]]),
                l(&[[0.03, 0.9], [0.07, 0.93]]),
            ],
        ),
        '±' => (
            0.55,
            vec![
                l(&[[0.0, 0.45], [0.55, 0.45]]),
                l(&[[0.27, 0.15], [0.27, 0.72]]),
                l(&[[0.0, 0.92], [0.55, 0.92]]),
            ],
        ),
        '≠' => (
            0.65,
            vec![
                l(&[[0.0, 0.48], [0.62, 0.48]]),
                l(&[[0.02, 0.75], [0.65, 0.75]]),
                l(&[[0.5, 0.2], [0.15, 1.02]]),
            ],
        ),
        '÷' => (
            0.6,
            vec![
                l(&[[0.28, 0.35], [0.31, 0.38]]),
                l(&[[0.0, 0.6], [0.6, 0.6]]),
                l(&[[0.28, 0.82], [0.31, 0.85]]),
            ],
        ),
        '<' => (0.5, vec![l(&[[0.5, 0.3], [0.0, 0.6], [0.5, 0.9]])]),
        '>' => (0.5, vec![l(&[[0.0, 0.3], [0.5, 0.6], [0.0, 0.9]])]),
        '≤' => (
            0.55,
            vec![
                l(&[[0.5, 0.2], [0.0, 0.48], [0.5, 0.76]]),
                l(&[[0.0, 1.0], [0.52, 1.0]]),
            ],
        ),
        '≥' => (
            0.55,
            vec![
                l(&[[0.0, 0.2], [0.5, 0.48], [0.0, 0.76]]),
                l(&[[0.0, 1.0], [0.52, 1.0]]),
            ],
        ),
        '⇒' => (
            0.95,
            vec![
                l(&[[0.0, 0.48], [0.62, 0.48]]),
                l(&[[0.02, 0.75], [0.65, 0.75]]),
                l(&[[0.62, 0.25], [0.92, 0.61], [0.6, 0.98]]),
            ],
        ),
        '→' => (
            0.9,
            vec![
                l(&[[0.0, 0.6], [0.85, 0.6]]),
                l(&[[0.62, 0.38], [0.88, 0.6], [0.6, 0.83]]),
            ],
        ),
        '(' => (
            0.25,
            vec![r(&[[0.22, -0.05], [0.02, 0.35], [0.03, 0.75], [0.24, 1.1]])],
        ),
        ')' => (
            0.25,
            vec![r(&[[0.02, -0.05], [0.22, 0.35], [0.21, 0.75], [0.0, 1.1]])],
        ),
        '|' => (0.05, vec![l(&[[0.02, -0.1], [0.02, 1.15]])]),
        ' ' => (0.3, vec![]),
        _ => panic!("no glyph {c}"),
    }
}

// ---------- Page ----------

/// Signs math mode is to find in a calculation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Signs {
    bars: usize,
    roots: usize,
    equals: usize,
    compare: usize,
    implies: usize,
    underlines: usize,
}

/// Writing a sign must cover: element ids of the writing, which kind.
struct Cover {
    root: bool,
    /// x left, x right of the writing it belongs to.
    span: [f32; 2],
    /// Middle height (bar) or top and base line of the writing (root).
    y: [f32; 2],
}

struct Page {
    elements: Vec<Element>,
    kinds: BTreeMap<String, &'static str>,
    hand: Hand,
    next: usize,
    cover: Vec<Cover>,
    log: Vec<String>,
    /// Time spent in the recognition alone.
    spent: std::time::Duration,
    /// Every stroke as it was written, for the picture.
    written: Vec<Element>,
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    TopDown,
    BarFirst,
    BarLast,
}

impl Page {
    fn new(hand: Hand) -> Page {
        Page {
            elements: vec![],
            kinds: BTreeMap::new(),
            hand,
            next: 0,
            cover: vec![],
            log: vec![],
            spent: std::time::Duration::ZERO,
            written: vec![],
        }
    }

    /// One finished pen stroke, handled like `Editor::try_math`.
    fn pen(&mut self, pts: &[P], round: bool) {
        self.next += 1;
        let st = self.hand.write(format!("s{}", self.next), pts, round);
        self.written.push(Element::Stroke(st.clone()));
        let ink_of = |s: &Stroke| Ink::new(&s.id, s.p.iter().map(|v| *v as f32).collect());
        let new = ink_of(&st);
        if st.p.len() < 6 {
            self.elements.push(Element::Stroke(st));
            return;
        }
        let mut ink: Vec<Ink> = self
            .elements
            .iter()
            .filter_map(|e| match e {
                Element::Stroke(o) => Some(ink_of(o)),
                Element::Shape(sh) => math::upright_shape(sh),
                _ => None,
            })
            .filter(|i| {
                i.r >= new.l - 150.0
                    && i.l <= new.r + 150.0
                    && i.b >= new.t - 150.0
                    && i.t <= new.b + 150.0
            })
            .collect();
        ink.push(new.clone());
        let session = math::session_of(&self.elements);
        let start = std::time::Instant::now();
        let (plan, _) = math::process(&new, &ink, &session.bars, &session.roots, &session.locked);
        self.spent += start.elapsed();
        if let Err(why) = math::analyze_sign_why(&new.pts) {
            self.log.push(format!("{} no root: {why}", new.id));
        }
        let Some(plan) = plan else {
            self.elements.push(Element::Stroke(st));
            return;
        };
        let mut remove: HashSet<String> = plan.remove.iter().cloned().collect();
        remove.extend(plan.outs.iter().filter_map(|o| o.replaces.clone()));
        self.elements
            .retain(|e| e.id().is_none_or(|id| !remove.contains(id)));
        if plan.keep_new {
            self.elements.push(Element::Stroke(st));
        }
        for out in &plan.outs {
            self.next += 1;
            let id = format!("m{}", self.next);
            let kind = match plan.sign {
                CompareSign::Equals => "equals",
                CompareSign::Compare => "compare",
                CompareSign::Implies => "implies",
                CompareSign::None if out.is_root => "root",
                CompareSign::None if out.is_stroke => "underline",
                CompareSign::None => "bar",
            };
            self.log.push(format!(
                "{} -> {kind} {:?} replaces {:?}",
                new.id, out.meta, out.replaces
            ));
            self.kinds.insert(id.clone(), kind);
            let mut extra = Extra::default();
            math::set_mark(&mut extra, math::mark_of(out));
            let p: Vec<f64> = out.pts.iter().map(|v| f64::from(*v)).collect();
            let (pen, c, w) = ("BALLPOINT".to_string(), -16777216, 1.4);
            self.elements.push(if out.is_root || out.is_stroke {
                Element::Stroke(Stroke {
                    id,
                    pen,
                    c,
                    w,
                    p,
                    d: None,
                    extra,
                })
            } else {
                Element::Shape(Shape {
                    id,
                    k: "LINE".into(),
                    pen,
                    c,
                    w,
                    p,
                    d: None,
                    f: None,
                    extra,
                })
            });
        }
    }

    fn signs(&self) -> Signs {
        let n = |k: &str| {
            self.elements
                .iter()
                .filter(|e| {
                    e.id()
                        .and_then(|id| self.kinds.get(id))
                        .is_some_and(|v| *v == k)
                })
                .count()
        };
        Signs {
            bars: n("bar"),
            roots: n("root"),
            equals: n("equals").div_ceil(2),
            compare: n("compare").div_ceil(2),
            implies: n("implies").div_ceil(3),
            underlines: n("underline").div_ceil(2),
        }
    }

    /// Does every bar and root cover its own writing and not much more?
    fn covered(&self) -> Result<(), String> {
        let s = self.hand.size;
        let session = math::session_of(&self.elements);
        for c in &self.cover {
            let middle = (c.span[0] + c.span[1]) / 2.0;
            let found = if c.root {
                session
                    .roots
                    .iter()
                    .filter(|r| {
                        r.tx < middle && r.end_x > middle && (r.top - c.y[0]).abs() < 1.2 * s
                    })
                    .map(|r| [r.tx, r.end_x])
                    .next()
            } else {
                session
                    .bars
                    .iter()
                    .filter(|b| b.x1 < middle && b.x2 > middle && (b.y - c.y[0]).abs() < 0.6 * s)
                    .map(|b| [b.x1, b.x2])
                    .next()
            };
            let what = if c.root { "root" } else { "bar" };
            let Some([l, r]) = found else {
                return Err(format!("{what} missing at {:?}", c.span));
            };
            let (short, long) = (0.3 * s, 1.0 * s + 6.0);
            if l > c.span[0] + short || r < c.span[1] - short {
                return Err(format!("{what} too short {l:.0}..{r:.0} for {:?}", c.span));
            }
            if l < c.span[0] - long || r > c.span[1] + long {
                return Err(format!("{what} too long {l:.0}..{r:.0} for {:?}", c.span));
            }
        }
        Ok(())
    }

    /// Writes `text` from `x` on the base line `base` in digits `k` times the usual height. Returns where it ends.
    fn text(&mut self, text: &str, mut x: f32, base: f32, k: f32) -> f32 {
        let s = self.hand.size * k;
        for c in text.chars() {
            let (c, up, small) = match c {
                '²' => ('2', 0.6, 0.5),
                '³' => ('3', 0.6, 0.5),
                c => (c, 0.0, 1.0),
            };
            let (w, strokes) = glyph(c);
            for (round, pts) in strokes {
                let at: Vec<P> = pts
                    .iter()
                    .map(|p| {
                        [
                            x + p[0] * s * small,
                            base - up * s + (p[1] - 1.0) * s * small,
                        ]
                    })
                    .collect();
                self.pen(&at, round);
            }
            let gap = self
                .hand
                .rnd
                .within(0.18, 0.18 + 0.2 * (0.3 + self.hand.mess));
            x += w * s * small + gap * s;
        }
        x
    }

    fn width(&self, text: &str, k: f32) -> f32 {
        text.chars()
            .map(|c| match c {
                '²' | '³' => glyph('2').0 * 0.5 + 0.25,
                c => glyph(c).0 + 0.25,
            })
            .sum::<f32>()
            * self.hand.size
            * k
    }

    fn bar(&mut self, l: f32, r: f32, y: f32) {
        let over = self.hand.size * self.hand.rnd.within(-0.05, 0.35);
        self.pen(&[[l - over, y], [r + over, y]], false);
    }

    /// A fraction whose bar lies on the math axis of the line with base line `base`.
    fn fraction(&mut self, up: &str, down: &str, x: f32, base: f32, order: Order) -> f32 {
        let s = self.hand.size;
        let y = base - 0.4 * s;
        let (wu, wd) = (self.width(up, 1.0), self.width(down, 1.0));
        let w = wu.max(wd);
        let (gap_u, gap_d) = (
            self.hand.rnd.within(0.15, 0.45) * s,
            self.hand.rnd.within(0.15, 0.45) * s,
        );
        if order == Order::BarFirst {
            self.bar(x, x + w - 0.2 * s, y);
        }
        let xu = x + (w - wu) / 2.0;
        let end_u = self.text(up, xu, y - gap_u, 1.0);
        if order == Order::TopDown {
            self.bar(x, x + w - 0.2 * s, y);
        }
        let xd = x + (w - wd) / 2.0;
        let end_d = self.text(down, xd, y + gap_d + s, 1.0);
        if order == Order::BarLast {
            self.bar(x, x + w - 0.2 * s, y);
        }
        self.cover.push(Cover {
            root: false,
            span: [xu.min(xd), end_u.max(end_d) - 0.25 * s],
            y: [y, y],
        });
        x + w + 0.4 * s
    }

    /// Root sign for writing from `x` to `end` between `top` and `base`. `parts` = strokes it is written in.
    fn root_sign(&mut self, x: f32, end: f32, top: f32, base: f32, parts: usize) {
        let s = self.hand.size;
        let t = top - self.hand.rnd.within(0.12, 0.35) * s;
        let b = base + self.hand.rnd.within(-0.05, 0.12) * s;
        let h = b - t;
        let foot = x - self.hand.rnd.within(0.2, 0.4) * s.min(h);
        let peak = x - self.hand.rnd.within(0.0, 0.08) * s;
        let knee = [
            foot - self.hand.rnd.within(0.12, 0.3) * s,
            t + self.hand.rnd.within(0.42, 0.66) * h,
        ];
        let mut pts = vec![];
        if self.hand.rnd.unit() < 0.6 {
            pts.push([
                knee[0] - 0.2 * s,
                knee[1] + self.hand.rnd.within(0.05, 0.2) * s,
            ]);
        }
        pts.extend([knee, [foot, b], [peak, t]]);
        let end = end + self.hand.rnd.within(0.0, 0.3) * s;
        if parts == 1 {
            pts.push([end, t]);
            if self.hand.rnd.unit() < 0.3 {
                pts.push([end, t + 0.2 * s]);
            }
            self.pen(&pts, false);
        } else {
            self.pen(&pts, false);
            self.pen(&[[peak, t], [end, t]], false);
        }
    }

    fn root(&mut self, inner: &str, x: f32, base: f32, parts: usize, sign_first: bool) -> f32 {
        let s = self.hand.size;
        let x = x + 0.75 * s;
        let guess = x + self.width(inner, 1.0) - 0.2 * s;
        let end = if sign_first {
            self.root_sign(x, guess, base - s, base, parts);
            self.text(inner, x + 0.1 * s, base, 1.0)
        } else {
            let end = self.text(inner, x + 0.1 * s, base, 1.0);
            self.root_sign(x, end - 0.2 * s, base - s, base, parts);
            end
        };
        self.cover.push(Cover {
            root: true,
            span: [x + 0.1 * s, end - 0.25 * s],
            y: [base - s, base],
        });
        end + 0.25 * s
    }
}

type Scene = (&'static str, Signs, fn(&mut Page));

const X: f32 = 60.0;
const Y: f32 = 300.0;

fn scenes() -> Vec<Scene> {
    let none = Signs::default();
    let bars = |n| Signs { bars: n, ..none };
    let roots = |n| Signs { roots: n, ..none };
    let eq = |n| Signs { equals: n, ..none };
    let cmp = Signs { compare: 1, ..none };
    macro_rules! text {
        ($t:literal, $want:expr) => {
            (
                $t,
                $want,
                (|p: &mut Page| {
                    p.text($t, X, Y, 1.0);
                }) as fn(&mut Page),
            )
        };
    }
    vec![
        // Fractions
        ("3/4", bars(1), |p| {
            p.fraction("3", "4", X, Y, Order::TopDown);
        }),
        ("3/4 bar first", bars(1), |p| {
            p.fraction("3", "4", X, Y, Order::BarFirst);
        }),
        ("3/4 bar last", bars(1), |p| {
            p.fraction("3", "4", X, Y, Order::BarLast);
        }),
        ("1/x", bars(1), |p| {
            p.fraction("1", "x", X, Y, Order::TopDown);
        }),
        ("x²+1 / 2x", bars(1), |p| {
            p.fraction("x²+1", "2x", X, Y, Order::TopDown);
        }),
        ("a-b / a+b", bars(1), |p| {
            p.fraction("a-b", "a+b", X, Y, Order::TopDown);
        }),
        ("1 / x²-5x+6", bars(1), |p| {
            p.fraction("1", "x²-5x+6", X, Y, Order::TopDown);
        }),
        ("-5 / 3", bars(1), |p| {
            p.fraction("-5", "3", X, Y, Order::TopDown);
        }),
        ("3 / -5 bar first", bars(1), |p| {
            p.fraction("3", "-5", X, Y, Order::BarFirst);
        }),
        ("x²-1 / x-1 bar first", bars(1), |p| {
            p.fraction("x²-1", "x-1", X, Y, Order::BarFirst);
        }),
        ("-3/5", bars(1), |p| {
            let x = p.text("-", X, Y, 1.0);
            p.fraction("3", "5", x, Y, Order::TopDown);
        }),
        (
            "1/2 = 3",
            Signs {
                equals: 1,
                ..bars(1)
            },
            |p| {
                let x = p.fraction("1", "2", X, Y, Order::TopDown);
                p.text("=3", x, Y, 1.0);
            },
        ),
        (
            "x = 1/2",
            Signs {
                equals: 1,
                ..bars(1)
            },
            |p| {
                let x = p.text("x=", X, Y, 1.0);
                p.fraction("1", "2", x, Y, Order::TopDown);
            },
        ),
        (
            "1/2 + 3/4 = 5/4",
            Signs {
                equals: 1,
                ..bars(3)
            },
            |p| {
                let x = p.fraction("1", "2", X, Y, Order::TopDown);
                let x = p.text("+", x, Y, 1.0);
                let x = p.fraction("3", "4", x, Y, Order::TopDown);
                let x = p.text("=", x, Y, 1.0);
                p.fraction("5", "4", x, Y, Order::TopDown);
            },
        ),
        (
            "a/b = -c/x",
            Signs {
                equals: 1,
                ..bars(2)
            },
            |p| {
                let x = p.fraction("a", "b", X, Y, Order::TopDown);
                let x = p.text("=-", x, Y, 1.0);
                p.fraction("5", "x", x, Y, Order::TopDown);
            },
        ),
        // 1, 7 and c, which look like "<" and ">" in fast writing
        ("1 over 2", bars(1), |p| {
            p.fraction("1", "2", X, Y, Order::TopDown);
        }),
        ("1 over 2, bar first", bars(1), |p| {
            p.fraction("1", "2", X, Y, Order::BarFirst);
        }),
        ("3 over 1", bars(1), |p| {
            p.fraction("3", "1", X, Y, Order::TopDown);
        }),
        ("3 over 1, bar first", bars(1), |p| {
            p.fraction("3", "1", X, Y, Order::BarFirst);
        }),
        ("a+1 over b+1", bars(1), |p| {
            p.fraction("a+1", "b+1", X, Y, Order::TopDown);
        }),
        ("a+1", none, |p| {
            p.text("a+1", X, Y, 1.0);
        }),
        ("x=1+1", eq(1), |p| {
            p.text("x=1+1", X, Y, 1.0);
        }),
        ("1 like > over 2", bars(1), |p| {
            p.fraction("¹", "2", X, Y, Order::TopDown);
        }),
        ("1 like > over 2, bar first", bars(1), |p| {
            p.fraction("¹", "2", X, Y, Order::BarFirst);
        }),
        ("3 over 1 like >", bars(1), |p| {
            p.fraction("3", "¹", X, Y, Order::TopDown);
        }),
        ("3 over 1 like >, bar first", bars(1), |p| {
            p.fraction("3", "¹", X, Y, Order::BarFirst);
        }),
        ("a+1 like > over b+1 like >", bars(1), |p| {
            p.fraction("a+¹", "b+¹", X, Y, Order::TopDown);
        }),
        ("a+1 like >", none, |p| {
            p.text("a+¹", X, Y, 1.0);
        }),
        ("x=1 like >+1 like >", eq(1), |p| {
            p.text("x=¹+¹", X, Y, 1.0);
        }),
        ("7 over 2", bars(1), |p| {
            p.fraction("7", "2", X, Y, Order::TopDown);
        }),
        ("7 over 2, bar first", bars(1), |p| {
            p.fraction("7", "2", X, Y, Order::BarFirst);
        }),
        ("3 over 7", bars(1), |p| {
            p.fraction("3", "7", X, Y, Order::TopDown);
        }),
        ("3 over 7, bar first", bars(1), |p| {
            p.fraction("3", "7", X, Y, Order::BarFirst);
        }),
        ("a+7 over b+7", bars(1), |p| {
            p.fraction("a+7", "b+7", X, Y, Order::TopDown);
        }),
        ("a+7", none, |p| {
            p.text("a+7", X, Y, 1.0);
        }),
        ("x=7+7", eq(1), |p| {
            p.text("x=7+7", X, Y, 1.0);
        }),
        ("7 like > over 2", bars(1), |p| {
            p.fraction("⁷", "2", X, Y, Order::TopDown);
        }),
        ("7 like > over 2, bar first", bars(1), |p| {
            p.fraction("⁷", "2", X, Y, Order::BarFirst);
        }),
        ("3 over 7 like >", bars(1), |p| {
            p.fraction("3", "⁷", X, Y, Order::TopDown);
        }),
        ("3 over 7 like >, bar first", bars(1), |p| {
            p.fraction("3", "⁷", X, Y, Order::BarFirst);
        }),
        ("a+7 like > over b+7 like >", bars(1), |p| {
            p.fraction("a+⁷", "b+⁷", X, Y, Order::TopDown);
        }),
        ("a+7 like >", none, |p| {
            p.text("a+⁷", X, Y, 1.0);
        }),
        ("x=7 like >+7 like >", eq(1), |p| {
            p.text("x=⁷+⁷", X, Y, 1.0);
        }),
        ("c over 2", bars(1), |p| {
            p.fraction("c", "2", X, Y, Order::TopDown);
        }),
        ("c over 2, bar first", bars(1), |p| {
            p.fraction("c", "2", X, Y, Order::BarFirst);
        }),
        ("3 over c", bars(1), |p| {
            p.fraction("3", "c", X, Y, Order::TopDown);
        }),
        ("3 over c, bar first", bars(1), |p| {
            p.fraction("3", "c", X, Y, Order::BarFirst);
        }),
        ("a+c over b+c", bars(1), |p| {
            p.fraction("a+c", "b+c", X, Y, Order::TopDown);
        }),
        ("a+c", none, |p| {
            p.text("a+c", X, Y, 1.0);
        }),
        ("x=c+c", eq(1), |p| {
            p.text("x=c+c", X, Y, 1.0);
        }),
        // Roots
        ("root, then 2", roots(1), |p| {
            p.root("2", X, Y, 1, true);
        }),
        ("2, then root", roots(1), |p| {
            p.root("2", X, Y, 1, false);
        }),
        ("root x²+1", roots(1), |p| {
            p.root("x²+1", X, Y, 1, true);
        }),
        ("x²+1, then root", roots(1), |p| {
            p.root("x²+1", X, Y, 1, false);
        }),
        ("root in two strokes", roots(1), |p| {
            p.root("a+b", X, Y, 2, true);
        }),
        ("a+b, root in two strokes", roots(1), |p| {
            p.root("a+b", X, Y, 2, false);
        }),
        (
            "root 9 = 3",
            Signs {
                equals: 1,
                ..roots(1)
            },
            |p| {
                let x = p.root("9", X, Y, 1, true);
                p.text("=3", x, Y, 1.0);
            },
        ),
        ("2 root 3 + 5", roots(1), |p| {
            let x = p.text("2", X, Y, 1.0);
            let x = p.root("3", x, Y, 1, true);
            p.text("+5", x, Y, 1.0);
        }),
        ("root 2 · root 3", roots(2), |p| {
            let x = p.root("2", X, Y, 1, true);
            let x = p.text("·", x, Y, 1.0);
            p.root("3", x, Y, 1, true);
        }),
        (
            "root 3 / 2",
            Signs {
                roots: 1,
                ..bars(1)
            },
            |p| {
                let s = p.hand.size;
                p.root("3", X, Y, 1, true);
                p.bar(X, X + 1.4 * s, Y + 0.35 * s);
                p.text("2", X + 0.5 * s, Y + 1.65 * s, 1.0);
                p.cover.push(Cover {
                    root: false,
                    span: [X + 0.4 * s, X + 1.3 * s],
                    y: [Y + 0.35 * s; 2],
                });
            },
        ),
        (
            "1 / root 2",
            Signs {
                roots: 1,
                ..bars(1)
            },
            |p| {
                let s = p.hand.size;
                p.text("1", X + 0.6 * s, Y - 0.35 * s, 1.0);
                p.bar(X, X + 1.4 * s, Y);
                p.root("2", X, Y + 1.55 * s, 1, true);
                p.cover.push(Cover {
                    root: false,
                    span: [X + 0.3 * s, X + 1.3 * s],
                    y: [Y; 2],
                });
            },
        ),
        (
            "root of 1/2",
            Signs {
                roots: 1,
                ..bars(1)
            },
            |p| {
                let s = p.hand.size;
                p.fraction("1", "2", X + s, Y, Order::TopDown);
                p.root_sign(X + 0.8 * s, X + 1.9 * s, Y - 1.8 * s, Y + s, 1);
                p.cover.push(Cover {
                    root: true,
                    span: [X + s, X + 1.6 * s],
                    y: [Y - 1.8 * s, Y + s],
                });
            },
        ),
        // Equals
        text!("x=3", eq(1)),
        text!("y=x+4", eq(1)),
        text!("x=7", eq(1)),
        text!("x=1", eq(1)),
        text!("x=-5", eq(1)),
        text!("a-b=-2", eq(1)),
        text!("5-3=2", eq(1)),
        text!("a=b=5", eq(2)),
        ("x = 3 over y = 5", eq(2), |p| {
            p.text("x=3", X, Y, 1.0);
            let s = p.hand.size;
            p.text("y=5", X, Y + 1.7 * s, 1.0);
        }),
        ("three lines, = below =", eq(3), |p| {
            let s = p.hand.size;
            p.text("2x+1=5", X, Y, 1.0);
            p.text("2x=4", X + 0.9 * s, Y + 1.5 * s, 1.0);
            p.text("x=2", X + 1.7 * s, Y + 3.0 * s, 1.0);
        }),
        ("= under writing", eq(1), |p| {
            p.text("ab5a29", X, Y, 1.0);
            let s = p.hand.size;
            p.text("x=8", X, Y + 1.45 * s, 1.0);
        }),
        // Comparison and arrows
        text!("x≥3", cmp),
        text!("x≤5", cmp),
        text!("x≤-5", cmp),
        text!("x<3", none),
        text!("x>5", none),
        text!("a⇒b", Signs { implies: 1, ..none }),
        text!(
            "x=2⇒y=5",
            Signs {
                implies: 1,
                ..eq(2)
            }
        ),
        // Double underline
        (
            "x = 5 underlined twice",
            Signs {
                underlines: 1,
                ..eq(1)
            },
            |p| {
                let s = p.hand.size;
                let end = p.text("x=5", X, Y, 1.0);
                p.pen(&[[X, Y + 0.3 * s], [end - 0.2 * s, Y + 0.3 * s]], false);
                p.pen(&[[X, Y + 0.55 * s], [end - 0.2 * s, Y + 0.55 * s]], false);
            },
        ),
        // Nothing to find
        text!("5-3", none),
        text!("a+b-5", none),
        text!("2·3-4:2", none),
        text!("x²-5x+6", none),
        text!("(a-b)(a+b)", none),
        text!("a±b", none),
        text!("a≠b", eq(1)),
        text!("8÷2", none),
        text!("x→5", none),
        text!("EFTHI", none),
        text!("VvMNWur", none),
        text!("nzti", none),
        text!("ππ+t", none),
        text!("0123456789", none),
        ("7 with a cross bar", none, |p| {
            p.text("\u{37e}+\u{37e}5", X, Y, 1.0);
        }),
        ("tick beside writing", none, |p| {
            p.text("a5 ✓", X, Y, 1.0);
        }),
        ("one underline", none, |p| {
            let s = p.hand.size;
            let end = p.text("ab5", X, Y, 1.0);
            p.pen(&[[X, Y + 0.3 * s], [end, Y + 0.3 * s]], false);
        }),
        ("lines of differences", none, |p| {
            let s = p.hand.size;
            for (i, t) in ["5-3-2", "a-b-5", "8-x-4"].iter().enumerate() {
                p.text(t, X, Y + 1.45 * s * i as f32, 1.0);
            }
        }),
        ("words in tight lines", none, |p| {
            let s = p.hand.size;
            for (i, t) in ["nTab5", "Fr5zi", "E57tj"].iter().enumerate() {
                p.text(t, X, Y + 1.4 * s * i as f32, 1.0);
            }
        }),
        ("minus under minus", none, |p| {
            let s = p.hand.size;
            p.text("a-b", X, Y, 1.0);
            p.text("5-2", X, Y + 1.7 * s, 1.0);
        }),
    ]
}

/// Time per pen stroke on a page full of calculations (`--ignored --nocapture`, with `--release`).
#[test]
#[ignore = "measurement"]
fn time_per_pen_stroke_on_a_full_page() {
    let mut page = Page::new(Hand::new(3, 0.6));
    page.hand.size = 9.0;
    let mut worst = std::time::Duration::ZERO;
    let mut last = std::time::Duration::ZERO;
    for row in 0..14 {
        let (before, spent) = (page.next, page.spent);
        let mut x = 30.0;
        for _ in 0..4 {
            x = page.text("x²-5=", x, 100.0 + 24.0 * row as f32, 1.0);
            x = page.fraction("a-b", "2", x, 100.0 + 24.0 * row as f32, Order::TopDown);
            x = page.root("3-x", x, 100.0 + 24.0 * row as f32, 1, true);
        }
        last = (page.spent - spent) / (page.next - before).max(1) as u32;
        worst = worst.max(last);
    }
    println!(
        "{} strokes, last row {last:?} per stroke, slowest row {worst:?}",
        page.elements.len()
    );
}

/// Prints the page of every scene as SVG paths, as written and as math mode leaves it (its signs in blue):
/// `scene|written|<g>…` and `scene|result|<g>…`, each fitted into 220 x 100.
#[test]
#[ignore = "prints pictures"]
fn pictures_of_the_pages() {
    let number = |key: &str, usual: f32| {
        std::env::var(key)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(usual)
    };
    let (seed, mess) = (
        number("KRITZL_MATH_SEED", 1.0) as u64,
        number("KRITZL_MATH_MESS", 0.6),
    );
    for (name, _, write) in scenes() {
        let mut page = Page::new(Hand::new(seed, mess));
        write(&mut page);
        let lines = |elements: &[Element]| -> Vec<(bool, Vec<[f64; 2]>)> {
            elements
                .iter()
                .filter_map(|e| match e {
                    Element::Stroke(s) => Some((
                        page.kinds.contains_key(&s.id),
                        s.p.chunks(3).map(|q| [q[0], q[1]]).collect(),
                    )),
                    Element::Shape(s) => {
                        Some((true, s.p.chunks(2).map(|q| [q[0], q[1]]).collect()))
                    }
                    _ => None,
                })
                .collect()
        };
        let written = lines(&page.written);
        let all = || written.iter().flat_map(|l| &l.1);
        let least = |c: usize| all().map(|q| q[c]).fold(f64::MAX, f64::min);
        let most = |c: usize| all().map(|q| q[c]).fold(f64::MIN, f64::max);
        let (l, t, r, b) = (least(0), least(1), most(0), most(1));
        let zoom = (190.0 / (r - l)).min(75.0 / (b - t)).min(4.0);
        for (what, lines) in [("written", &written), ("result", &lines(&page.elements))] {
            let mut svg = String::new();
            for (sign, line) in lines {
                let at: Vec<String> = line
                    .iter()
                    .map(|q| {
                        let x = 110.0 + (q[0] - (l + r) / 2.0) * zoom;
                        let y = 50.0 + (q[1] - (t + b) / 2.0) * zoom;
                        format!("{x:.1},{y:.1}")
                    })
                    .collect();
                let class = if *sign { "sign" } else { "ink" };
                svg += &format!("<polyline class='{class}' points='{}'/>", at.join(" "));
            }
            println!("{name}|{what}|<g>{svg}</g>");
        }
    }
}

const HANDS: [(&str, f32); 3] = [("neat", 0.25), ("normal", 0.6), ("hasty", 1.0)];
const WRITERS: u64 = 60;

/// Share of correct pages per scene and hand, seeds from `first` on. The scenes run side by side.
fn run(first: u64) -> Vec<(&'static str, [f32; 3])> {
    let show = std::env::var("KRITZL_MATH_SHOW").ok();
    let show = show.as_deref();
    let scenes: Vec<Scene> = scenes()
        .into_iter()
        .filter(|s| show.is_none_or(|name| name == s.0))
        .collect();
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 6);
    let share = scenes.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = scenes
            .chunks(share)
            .map(|part| scope.spawn(move || score(part, first, show)))
            .collect();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap())
            .collect()
    })
}

fn score(scenes: &[Scene], first: u64, show: Option<&str>) -> Vec<(&'static str, [f32; 3])> {
    scenes
        .iter()
        .map(|(name, want, write)| {
            let share = HANDS.map(|(hand, mess)| {
                let ok = (first..first + WRITERS)
                    .filter(|seed| {
                        let mut page = Page::new(Hand::new(*seed, mess));
                        write(&mut page);
                        let (got, cover) = (page.signs(), page.covered());
                        let right = got == *want && cover.is_ok();
                        if !right && show.is_some() {
                            println!(
                                "{name} {hand} {seed} size {:.1}: {got:?} {cover:?}",
                                page.hand.size
                            );
                            page.log.iter().for_each(|l| println!("    {l}"));
                        }
                        right
                    })
                    .count();
                ok as f32 / WRITERS as f32
            });
            (*name, share)
        })
        .collect()
}

#[test]
fn whole_calculations_come_out_right_in_many_hands() {
    let first = std::env::var("KRITZL_MATH_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let table = run(first);
    println!(
        "{:<28}{:>8}{:>8}{:>8}",
        "", HANDS[0].0, HANDS[1].0, HANDS[2].0
    );
    let mut sum = [0f32; 3];
    for (name, share) in &table {
        println!(
            "{name:<28}{:>7.0}%{:>7.0}%{:>7.0}%",
            share[0] * 100.0,
            share[1] * 100.0,
            share[2] * 100.0
        );
        (0..3).for_each(|i| sum[i] += share[i] / table.len() as f32);
    }
    println!(
        "{:<28}{:>7.1}%{:>7.1}%{:>7.1}%",
        "all",
        sum[0] * 100.0,
        sum[1] * 100.0,
        sum[2] * 100.0
    );
    if std::env::var_os("KRITZL_MATH_SHOW").is_some() {
        return;
    }
    // Measured 2026-12-31: 99.6 / 98.7 / 97.5 (the rules before this bench: 73 / 69 / 71). A lower result is a setback.
    for (i, least) in [0.985, 0.97, 0.945].iter().enumerate() {
        assert!(
            sum[i] >= *least,
            "{} hands: only {:.1} % right",
            HANDS[i].0,
            sum[i] * 100.0
        );
    }
    for (name, share) in &table {
        assert!(
            share[0] >= 0.85,
            "{name}: only {:.0} % right in neat writing",
            share[0] * 100.0
        );
    }
}
