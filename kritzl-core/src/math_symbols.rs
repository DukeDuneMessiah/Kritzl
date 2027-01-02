//! Math symbols via "draw and hold" (user request, 2026-11-09): a hand-drawn integral, sum sign or root sign
//! becomes a clean math shape from [`crate::geom::MATH_KINDS`] after briefly holding the pen,
//! just like lines, rectangles and circles. The rules are deliberately strict (order of the corners, aspect ratio,
//! hook of the integral) so ordinary letters like Z, S or J are not converted.
//!
//! Distinction: math mode (`math_mode.rs`, from the legacy Android MathAssist) cleans up fraction bars and roots over
//! an expression while writing; this is about single symbols as shapes.
use crate::{
    geom,
    shape_recognition::RecognizedShape,
    stroke_template::{Sample, TemplateSet},
    stroke_tools::simplify_indices,
};

type Point = [f64; 2];

/// Bounds (l, t, r, b) of the points.
fn bounds(points: &[Point]) -> (f64, f64, f64, f64) {
    points.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(l, t, r, b), p| (l.min(p[0]), t.min(p[1]), r.max(p[0]), b.max(p[1])),
    )
}

/// Frame (top left, top right, bottom left) in which the clean shape fills the drawn area.
fn frame(kind: &'static str, drawn: (f64, f64, f64, f64)) -> Option<RecognizedShape> {
    let unit = geom::math_paths(kind, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0])?;
    let all: Vec<Point> = unit.into_iter().flatten().collect();
    let (ul, ut, ur, ub) = bounds(&all);
    let (l, t, r, b) = drawn;
    let w = (r - l) / (ur - ul).max(1e-6);
    let h = (b - t) / (ub - ut).max(1e-6);
    let (ox, oy) = (l - ul * w, t - ut * h);
    let points = vec![ox, oy, ox + w, oy, ox, oy + h];
    points
        .iter()
        .all(|v| v.is_finite())
        .then_some(RecognizedShape { kind, points })
}

/// Finds the conditions in order among the corners: the first applies to the start, the last to the end.
fn in_order(vertices: &[[f64; 2]], checks: &[&dyn Fn([f64; 2]) -> bool]) -> Option<Vec<[f64; 2]>> {
    let (first, last) = (*vertices.first()?, *vertices.last()?);
    let (head, rest) = checks.split_first()?;
    let (tail, middle) = rest.split_last()?;
    if !head(first) || !tail(last) {
        return None;
    }
    let mut found = vec![first];
    let mut from = 1;
    for check in middle {
        let at = (from..vertices.len().saturating_sub(1)).find(|&i| check(vertices[i]))?;
        found.push(vertices[at]);
        from = at + 1;
    }
    found.push(last);
    Some(found)
}

/// Recognizes ∫, Σ, √ and single brackets ( ) [ ] { } in one stroke (x, y, pressure in page points).
/// `None` for everything else.
pub fn recognize_math(input: &[f64]) -> Option<RecognizedShape> {
    recognize_math_with(input, &TemplateSet::new())
}

/// Like [`recognize_math`], taught by the user's own examples ([`TemplateSet`]): a stroke the rules do not know becomes
/// the sign it resembles (any kind of the math menu), and a sign the user rejected stays ink. Without examples this is
/// exactly [`recognize_math`].
pub fn recognize_math_with(input: &[f64], templates: &TemplateSet) -> Option<RecognizedShape> {
    if !input.len().is_multiple_of(3) || input.len() < 18 || input.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let points: Vec<Point> = input
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| [p[0], p[1]])
        .collect();
    let (l, t, r, b) = bounds(&points);
    let (w, h) = (r - l, b - t);
    if w.max(h) < 14.0 || w < 1.0 || h < 1.0 {
        return None;
    }
    // A curved arrow can look like a round bracket with a small jitter at its end, or like an integral sign: the head
    // decides, an arrow stays an arrow (user reports 2026-12-05 and 2026-12-10).
    if crate::curve_shapes::recognize_curve_arrow(&points).is_some() {
        return None;
    }
    let drawn = (l, t, r, b);
    let by_rules = integral(&points, drawn)
        .or_else(|| sum(&points, drawn))
        .or_else(|| root(&points, drawn))
        .or_else(|| bracket(&points, drawn));
    if templates.is_empty() {
        return by_rules;
    }
    let sample = Sample::from_xyp_f64(input)?;
    if let Some(found) = by_rules {
        // "ROOT_HOOK" is a root for the examples.
        let family = found.kind.split('_').next().unwrap_or(found.kind);
        let vetoed = templates.rejects(&sample, found.kind) || templates.rejects(&sample, family);
        return (!vetoed).then_some(found);
    }
    let label = templates.recognize(&sample)?.label;
    let (kind, _) = geom::MATH_KINDS.iter().find(|(kind, _)| *kind == label)?;
    frame(kind, drawn)
}

/// Share of the hand's own deviation that stays in a smoothed sign, as in the overbar of a root.
const KEPT_JITTER: f64 = 0.15;

/// A recognized sign as the user's own stroke, only smoothed (setting "Geglättete Handschrift"): arcs run evenly,
/// straight parts are straight, corners stay sharp. `input` and result are x, y, pressure; `kind` is what
/// [`recognize_math`] found. The ends stay where they were drawn.
pub fn smooth_sign(input: &[f64], kind: &str) -> Vec<f64> {
    let Some(points) = evenly_spaced(input) else {
        return input.to_vec();
    };
    let last = points.len() - 1;
    let xy: Vec<Point> = points.iter().map(|p| [p[0], p[1]]).collect();
    let bounds = bounds(&xy);
    // Where the sign bends sharply, how widely its arcs are smoothed (share of the stroke's length), and up to which
    // bow (share of its length) a part is meant to be straight. A flat arc stays an arc.
    let (corners, width, bow) = match kind {
        k if k.starts_with("PAREN") => (vec![], 0.07, 0.0),
        k if k.contains("INTEGRAL") => (vec![], 0.03, 0.0),
        k if k.starts_with("BRACKET") => (
            bracket_corners(&xy, kind == "BRACKET_L", bounds),
            0.03,
            0.12,
        ),
        k if k == "SUM" || k.starts_with("ROOT") => (sharp_corners(&xy), 0.03, 0.12),
        _ => (sharp_corners(&xy), 0.03, 0.04),
    };
    let mut stops = vec![0];
    stops.extend(corners);
    stops.push(last);
    stops.dedup();
    let mut anchors: Vec<Point> = stops.iter().map(|&i| xy[i]).collect();
    if kind.starts_with("BRACKET") && anchors.len() == 4 {
        // Level arms and an upright back.
        let (l, t, r, b) = bounds;
        let back = if kind == "BRACKET_L" { l } else { r };
        let (from, to) = if xy[0][1] <= xy[last][1] {
            (t, b)
        } else {
            (b, t)
        };
        anchors = vec![
            [anchors[0][0], from],
            [back, from],
            [back, to],
            [anchors[3][0], to],
        ];
    }
    let sigma = width * last as f64;
    let mut out = Vec::with_capacity(input.len());
    for (k, ends) in stops.windows(2).enumerate() {
        let part = &xy[ends[0]..=ends[1]];
        let (a, b) = (anchors[k], anchors[k + 1]);
        let (from, to) = (part[0], part[part.len() - 1]);
        let chord = (to[0] - from[0]).hypot(to[1] - from[1]);
        let off = part
            .iter()
            .map(|p| geom::seg_dist(p[0], p[1], from[0], from[1], to[0], to[1]))
            .fold(0.0, f64::max);
        let straight = off <= bow * chord;
        // The corner belongs to the part before it.
        for i in usize::from(k > 0)..part.len() {
            let t = i as f64 / (part.len() - 1).max(1) as f64;
            let on = |p: Point, q: Point| [0, 1].map(|c| p[c] + (q[c] - p[c]) * t);
            let (even, drawn) = if straight {
                (on(a, b), on(from, to))
            } else {
                let even = averaged(part, i, sigma);
                (even, even)
            };
            let at = [0, 1].map(|c| even[c] + KEPT_JITTER * (part[i][c] - drawn[c]));
            let round = |v: f64| (v * 100.0).round() / 100.0;
            out.extend([round(at[0]), round(at[1]), points[ends[0] + i][2]]);
        }
    }
    // A root also gets the level overbar of math mode.
    if kind.starts_with("ROOT") {
        let src: Vec<f32> = out.iter().map(|v| *v as f32).collect();
        if let Some(root) = crate::math_mode::tidy_root(&src) {
            return root.into_iter().map(f64::from).collect();
        }
    }
    out
}

/// The stroke with points at equal distances: enough for a round arc, independent of the speed of the hand.
fn evenly_spaced(input: &[f64]) -> Option<Vec<[f64; 3]>> {
    const STEPS: usize = 96;
    let (src, rest) = input.as_chunks::<3>();
    if src.len() < 4 || !rest.is_empty() || input.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let step = |w: &[[f64; 3]]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    let length: f64 = src.windows(2).map(step).sum();
    if length <= 1e-6 {
        return None;
    }
    let mut out = Vec::with_capacity(STEPS + 1);
    let (mut i, mut before) = (0, 0.0);
    for k in 0..=STEPS {
        let target = length * k as f64 / STEPS as f64;
        while i + 2 < src.len() && before + step(&src[i..i + 2]) < target {
            before += step(&src[i..i + 2]);
            i += 1;
        }
        let t = ((target - before) / step(&src[i..i + 2]).max(1e-9)).clamp(0.0, 1.0);
        out.push([0, 1, 2].map(|c| src[i][c] + (src[i + 1][c] - src[i][c]) * t));
    }
    Some(out)
}

/// Mean of the neighbors weighted by a bell curve. Beyond the ends the part continues turned over, so its ends stay.
fn averaged(part: &[Point], i: usize, sigma: f64) -> Point {
    let last = part.len() as isize - 1;
    let at = |j: isize| -> Point {
        let mirrored = |end: Point, p: Point| [2.0 * end[0] - p[0], 2.0 * end[1] - p[1]];
        if j < 0 {
            mirrored(part[0], part[(-j).min(last) as usize])
        } else if j > last {
            mirrored(part[last as usize], part[(2 * last - j).max(0) as usize])
        } else {
            part[j as usize]
        }
    };
    let reach = (3.0 * sigma).ceil() as isize;
    let (mut sum, mut total) = ([0.0; 2], 0.0);
    for d in -reach..=reach {
        let weight = (-0.5 * (d as f64 / sigma.max(1e-6)).powi(2)).exp();
        let p = at(i as isize + d);
        sum[0] += weight * p[0];
        sum[1] += weight * p[1];
        total += weight;
    }
    [sum[0] / total, sum[1] / total]
}

/// The two corners of a square bracket: the points nearest to the corners of its frame on the closed side.
fn bracket_corners(xy: &[Point], opening: bool, (l, t, r, b): (f64, f64, f64, f64)) -> Vec<usize> {
    let x = if opening { l } else { r };
    let nearest = |y: f64| {
        (1..xy.len() - 1).min_by(|&i, &j| {
            let far = |i: usize| (xy[i][0] - x).hypot(xy[i][1] - y);
            far(i).total_cmp(&far(j))
        })
    };
    let mut found: Vec<usize> = [t, b].into_iter().filter_map(nearest).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Points where the stroke turns by more than about 70° within a short way (Σ, the point of a curly bracket).
fn sharp_corners(xy: &[Point]) -> Vec<usize> {
    const SPAN: usize = 4;
    let turn = |i: usize| {
        let (a, p, b) = (xy[i - SPAN], xy[i], xy[i + SPAN]);
        let (u, v) = ([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
        (u[0] * v[1] - u[1] * v[0])
            .atan2(u[0] * v[0] + u[1] * v[1])
            .abs()
    };
    let end = xy.len().saturating_sub(SPAN);
    let mut found: Vec<usize> = Vec::new();
    for i in SPAN..end {
        if turn(i) < 70_f64.to_radians() {
            continue;
        }
        match found.last_mut() {
            // One corner spans several points: the sharpest one counts.
            Some(last) if i - *last <= 2 * SPAN => {
                if turn(i) > turn(*last) {
                    *last = i;
                }
            }
            _ => found.push(i),
        }
    }
    found
}

/// Single bracket: tall, starting at the top and ending at the bottom (or vice versa), both ends on the same side.
/// Square has two sharp corners, curly a straight back with a point in the middle, round an arc.
fn bracket(points: &[Point], (l, t, r, b): (f64, f64, f64, f64)) -> Option<RecognizedShape> {
    let (w, h) = (r - l, b - t);
    if h < 1.5 * w || h < 14.0 || w < 0.1 * h {
        return None;
    }
    let n = |p: Point| ((p[0] - l) / w, (p[1] - t) / h);
    let (first, last) = (n(points[0]), n(*points.last()?));
    let (top, bottom) = if first.1 <= last.1 {
        (first, last)
    } else {
        (last, first)
    };
    if top.1 > 0.25 || bottom.1 < 0.75 {
        return None;
    }
    // Opening bracket: ends on the right. Closing: ends on the left.
    let opening = match (top.0, bottom.0) {
        (a, b) if a > 0.55 && b > 0.55 => true,
        (a, b) if a < 0.45 && b < 0.45 => false,
        _ => return None,
    };
    let kind = |open: &'static str, close: &'static str| if opening { open } else { close };
    // Depth: 0 on the side of the ends, 1 opposite.
    let depth = |p: (f64, f64)| if opening { 1.0 - p.0 } else { p.0 };
    // Written in one direction throughout (small jitter allowed).
    let sign = if first.1 <= last.1 { 1.0 } else { -1.0 };
    let back: f64 = points
        .windows(2)
        .map(|s| ((s[0][1] - s[1][1]) * sign).max(0.0))
        .sum();
    if back > 0.15 * h {
        return None;
    }
    // Square: two corners at the very top and bottom on the opposite side, horizontal arms.
    let xy: Vec<f64> = points.iter().flatten().copied().collect();
    let keep = simplify_indices(&xy, 0.08 * h).ok()?;
    let vertices: Vec<(f64, f64)> = keep.iter().map(|&i| n(points[i])).collect();
    let corners: Vec<_> = vertices
        .iter()
        .filter(|&&p| depth(p) > 0.75 && (p.1 < 0.12 || p.1 > 0.88))
        .collect();
    if (4..=5).contains(&vertices.len())
        && corners.iter().any(|p| p.1 < 0.12)
        && corners.iter().any(|p| p.1 > 0.88)
        && (top.1 < 0.12 && bottom.1 > 0.88)
    {
        return frame(kind("BRACKET_L", "BRACKET_R"), (l, t, r, b));
    }
    // Profile: depth at nine heights.
    let at = |v: f64| {
        points
            .iter()
            .map(|&p| n(p))
            .min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs()))
            .map(depth)
            .unwrap_or(0.0)
    };
    let mid = at(0.5).max(at(0.45)).max(at(0.55));
    let quart = (at(0.3) + at(0.7)) / 2.0;
    let outer = (at(0.1) + at(0.9)) / 2.0;
    if mid < 0.75 {
        return None;
    }
    let spine = (at(0.2) - at(0.35)).abs() < 0.18 && (at(0.65) - at(0.8)).abs() < 0.18;
    if spine && quart < 0.8 && mid - quart > 0.25 {
        return frame(kind("BRACE_L", "BRACE_R"), (l, t, r, b));
    }
    if mid - quart < 0.7 * (quart - outer) && outer < 0.8 {
        return frame(kind("PAREN_L", "PAREN_R"), (l, t, r, b));
    }
    None
}

/// Tall and narrow, starting at the top right with a hook to the left, ending at the bottom left, downward in between.
fn integral(points: &[Point], (l, t, r, b): (f64, f64, f64, f64)) -> Option<RecognizedShape> {
    let (w, h) = (r - l, b - t);
    if h < 1.8 * w || h < 20.0 {
        return None;
    }
    let (first, last) = (points[0], *points.last()?);
    let n = |p: Point| ((p[0] - l) / w, (p[1] - t) / h);
    let (fx, fy) = n(first);
    let (lx, ly) = n(last);
    if fx < 0.45 || fy > 0.35 || lx > 0.55 || ly < 0.65 || first[0] - last[0] < 0.2 * w {
        return None;
    }
    // Hook at the top: at the start first to the left (a J is written straight down from the top).
    let head = &points[..(points.len() / 4).max(2)];
    if head.iter().map(|p| p[0]).fold(f64::MAX, f64::min) > first[0] - 0.1 * w {
        return None;
    }
    // Downward overall: upward movement only in the hooks.
    let up: f64 = points
        .windows(2)
        .map(|s| (s[0][1] - s[1][1]).max(0.0))
        .sum();
    if up > 0.4 * h {
        return None;
    }
    // Not a straight slash.
    let deviation = points
        .iter()
        .map(|p| geom::seg_dist(p[0], p[1], first[0], first[1], last[0], last[1]))
        .fold(0.0, f64::max);
    if deviation < 0.08 * h {
        return None;
    }
    frame("INTEGRAL", (l, t, r, b))
}

/// Σ: start at the top right, to the left, diagonally to the middle, diagonally down to the left, to the right.
fn sum(points: &[Point], (l, t, r, b): (f64, f64, f64, f64)) -> Option<RecognizedShape> {
    let (w, h) = (r - l, b - t);
    if !(0.35..=2.5).contains(&(w / h)) {
        return None;
    }
    let xy: Vec<f64> = points.iter().flatten().copied().collect();
    let keep = simplify_indices(&xy, 0.06 * w.max(h)).ok()?;
    let vertices: Vec<Point> = keep.iter().map(|&i| points[i]).collect();
    if !(4..=11).contains(&vertices.len()) {
        return None;
    }
    let n = |p: Point| ((p[0] - l) / w, (p[1] - t) / h);
    in_order(
        &vertices,
        &[
            &|p| n(p).0 > 0.5 && n(p).1 < 0.35,
            &|p| n(p).0 < 0.35 && n(p).1 < 0.3,
            &|p| n(p).0 > 0.3 && (0.25..=0.75).contains(&n(p).1),
            &|p| n(p).0 < 0.35 && n(p).1 > 0.7,
            &|p| n(p).0 > 0.55 && n(p).1 > 0.65,
        ],
    )?;
    frame("SUM", (l, t, r, b))
}

/// √: start on the left, down to the foot, up to the peak, then a long stroke to the right.
fn root(points: &[Point], (l, t, r, b): (f64, f64, f64, f64)) -> Option<RecognizedShape> {
    let (w, h) = (r - l, b - t);
    if w < 0.6 * h || h < 10.0 {
        return None;
    }
    let xy: Vec<f64> = points.iter().flatten().copied().collect();
    let keep = simplify_indices(&xy, 0.07 * w.max(h)).ok()?;
    let mut vertices: Vec<Point> = keep.iter().map(|&i| points[i]).collect();
    let n = |p: Point| ((p[0] - l) / w, (p[1] - t) / h);
    // Many people end the bar with a short tick down (user wish 2026-12-12): the root keeps that tick.
    let hook = match vertices.as_slice() {
        [.., corner, end] => {
            let (dx, dy) = (end[0] - corner[0], end[1] - corner[1]);
            let (cx, cy) = n(*corner);
            cx > 0.8 && cy < 0.3 && dy > 0.06 * h && dy < 0.45 * h && dx.abs() < 0.6 * dy
        }
        _ => false,
    };
    if hook {
        vertices.pop();
    }
    if !(3..=8).contains(&vertices.len()) {
        return None;
    }
    let found = in_order(
        &vertices,
        &[
            &|p| n(p).0 < 0.35 && n(p).1 > 0.2,
            &|p| n(p).0 < 0.55 && n(p).1 > 0.75,
            &|p| n(p).0 < 0.75 && n(p).1 < 0.25,
            &|p| n(p).0 > 0.8 && n(p).1 < 0.3,
        ],
    )?;
    let (start, foot, peak, end) = (found[0], found[1], found[2], found[3]);
    // A tick can flatten a little at the end of its upstroke. A root needs a distinct, nearly level overbar: a quick
    // tick whose upstroke swings out to the right still climbs 20-30 % of that swing (GitHub #2: "the tick sign got
    // converted into a math root sign"), a written overbar about none.
    let bar_width = end[0] - peak[0];
    let bar_rise = (end[1] - peak[1]).abs();
    let over = bar_width >= 0.3 * w && bar_rise <= 0.12 * bar_width + 0.03 * h;
    (over && foot[0] < peak[0] && foot[1] > start[1] + 0.15 * h).then_some(())?;
    frame(if hook { "ROOT_HOOK" } else { "ROOT" }, (l, t, r, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clean shape as a dense stroke with slight jitter, as if by hand.
    fn drawn(kind: &str, l: f64, t: f64, w: f64, h: f64) -> Vec<f64> {
        let paths = geom::math_paths(kind, &[l, t, l + w, t, l, t + h]).unwrap();
        let mut out = Vec::new();
        for (i, pair) in paths[0].windows(2).enumerate() {
            for k in 0..6 {
                let f = k as f64 / 6.0;
                let jitter = ((i * 6 + k) as f64 * 0.37).sin() * 0.3;
                out.extend([
                    pair[0][0] + (pair[1][0] - pair[0][0]) * f + jitter,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * f - jitter,
                    0.5,
                ]);
            }
        }
        let last = paths[0].last().unwrap();
        out.extend([last[0], last[1], 0.5]);
        out
    }

    fn polyline(points: &[[f64; 2]]) -> Vec<f64> {
        let mut out = Vec::new();
        for pair in points.windows(2) {
            for k in 0..8 {
                let f = k as f64 / 8.0;
                out.extend([
                    pair[0][0] + (pair[1][0] - pair[0][0]) * f,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * f,
                    0.5,
                ]);
            }
        }
        let last = points.last().unwrap();
        out.extend([last[0], last[1], 0.5]);
        out
    }

    #[test]
    fn hand_drawn_integral_sum_and_root_become_math_shapes() {
        for (kind, w, h) in [
            ("INTEGRAL", 30.0, 90.0),
            ("SUM", 50.0, 60.0),
            ("ROOT", 80.0, 40.0),
        ] {
            let shape = recognize_math(&drawn(kind, 100.0, 200.0, w, h))
                .unwrap_or_else(|| panic!("{kind} nicht erkannt"));
            assert_eq!(shape.kind, kind);
            // The clean shape covers the drawn area.
            let element = shape.as_element(shape.points.clone(), "BALLPOINT", 0, 2.0);
            let bounds = geom::element_bounds(&element).unwrap();
            assert!(
                (bounds.l - 100.0).abs() < 4.0 && (bounds.t - 200.0).abs() < 4.0,
                "{kind}: {bounds:?}"
            );
            assert!((bounds.r - (100.0 + w)).abs() < 4.0 && (bounds.b - (200.0 + h)).abs() < 4.0);
        }
    }

    #[test]
    fn a_checkmark_with_a_rising_tail_is_not_a_root() {
        let tick = polyline(&[[0., 12.], [12., 40.], [29., 8.], [46., 1.]]);
        assert_ne!(recognize_math(&tick).map(|s| s.kind), Some("ROOT"));
    }

    /// User wish 2026-12-12: a root written with a short tick down at the end of the bar keeps that tick.
    #[test]
    fn a_root_with_a_tick_at_the_end_of_the_bar_becomes_the_hooked_root() {
        let hooked = polyline(&[
            [0., 25.],
            [6., 22.],
            [14., 40.],
            [24., 0.],
            [70., 0.],
            [70., 8.],
        ]);
        assert_eq!(recognize_math(&hooked).map(|s| s.kind), Some("ROOT_HOOK"));
        let plain = polyline(&[[0., 25.], [6., 22.], [14., 40.], [24., 0.], [70., 0.]]);
        assert_eq!(recognize_math(&plain).map(|s| s.kind), Some("ROOT"));
        // A long stroke down at the end is no tick: no root at all.
        let long = polyline(&[
            [0., 25.],
            [6., 22.],
            [14., 40.],
            [24., 0.],
            [70., 0.],
            [70., 38.],
        ]);
        assert_ne!(recognize_math(&long).map(|s| s.kind), Some("ROOT_HOOK"));
    }

    /// Root variants a hand really makes but the strict rules refuse (the stroke starts at the very top; a very long
    /// left leg; a bar that starts far from the peak).
    const CROOKED_ROOTS: [&[[f64; 2]]; 3] = [
        &[[0., 3.], [14., 40.], [26., 0.], [70., 0.]],
        &[[0., 1.], [10., 41.], [30., 2.], [66., 0.]],
        &[[0., 6.], [12., 40.], [24., 4.], [32., 0.], [72., 2.]],
    ];

    fn taught(label: &str, shapes: &[&[[f64; 2]]]) -> TemplateSet {
        let mut set = TemplateSet::new();
        for shape in shapes {
            let sample = Sample::from_xyp_f64(&polyline(shape)).unwrap();
            assert!(set.add(label, &sample, false));
        }
        set
    }

    #[test]
    fn a_crooked_root_the_rules_refuse_is_taken_once_the_user_has_taught_it() {
        let probe = polyline(&[[0., 4.], [13., 41.], [27., 1.], [69., 1.]]);
        assert_eq!(recognize_math(&probe), None, "premise: the rules refuse it");
        let set = taught("ROOT", &CROOKED_ROOTS);
        let shape = recognize_math_with(&probe, &set).expect("taught root");
        assert_eq!(shape.kind, "ROOT");
        // The clean root covers the drawn area, like a root from the rules.
        let element = shape.as_element(shape.points.clone(), "BALLPOINT", 0, 2.0);
        let area = geom::element_bounds(&element).unwrap();
        assert!(area.r - area.l > 60.0 && area.b - area.t > 30.0, "{area:?}");
    }

    #[test]
    fn taught_signs_do_not_catch_ticks_or_other_strokes() {
        let set = taught("ROOT", &CROOKED_ROOTS);
        let tick = polyline(&[[0., 20.], [12., 40.], [30., 4.], [44., 0.]]);
        let line = polyline(&[[0., 0.], [70., 3.]]);
        let zee = polyline(&[[0., 0.], [40., 0.], [0., 40.], [40., 40.]]);
        for (name, stroke) in [("tick", tick), ("line", line), ("Z", zee)] {
            assert_ne!(
                recognize_math_with(&stroke, &set).map(|s| s.kind),
                Some("ROOT"),
                "{name}"
            );
        }
    }

    #[test]
    fn a_rejected_example_keeps_the_rules_from_taking_a_stroke_for_a_root() {
        let plain = polyline(&[[0., 25.], [6., 22.], [14., 40.], [24., 0.], [70., 0.]]);
        assert_eq!(recognize_math(&plain).map(|s| s.kind), Some("ROOT"));
        let mut set = TemplateSet::new();
        set.add(
            "ROOT",
            &Sample::from_xyp_f64(&polyline(CROOKED_ROOTS[0])).unwrap(),
            false,
        );
        // Without a negative example the rules still decide.
        assert_eq!(
            recognize_math_with(&plain, &set).map(|s| s.kind),
            Some("ROOT")
        );
        // "This was not a root": the same kind of stroke stays ink from now on.
        set.add("ROOT", &Sample::from_xyp_f64(&plain).unwrap(), true);
        assert_eq!(recognize_math_with(&plain, &set), None);
    }

    #[test]
    fn without_examples_the_taught_variant_is_exactly_the_old_function() {
        let empty = TemplateSet::new();
        for shape in CROOKED_ROOTS {
            let stroke = polyline(shape);
            assert_eq!(
                recognize_math_with(&stroke, &empty),
                recognize_math(&stroke)
            );
        }
    }

    /// GitHub #2 (v0.4.2): quick ticks that swing out to the right at the top became roots when the pen rested.
    #[test]
    fn quick_ticks_swinging_out_to_the_right_stay_ticks_while_roots_with_a_short_bar_stay_roots() {
        let ticks: [&[[f64; 2]]; 6] = [
            &[[0., 20.], [12., 40.], [30., 4.], [44., 0.]],
            &[[0., 20.], [12., 40.], [28., 6.], [48., 2.]],
            &[[0., 22.], [10., 40.], [24., 5.], [32., 1.], [46., 0.]],
            &[[0., 25.], [10., 40.], [22., 8.], [30., 2.], [50., 1.]],
            &[[0., 10.], [12., 40.], [26., 6.], [45., 0.]],
            &[
                [0., 18.],
                [6., 30.],
                [12., 40.],
                [20., 25.],
                [28., 10.],
                [36., 3.],
                [48., 0.],
            ],
        ];
        for tick in ticks {
            assert_ne!(
                recognize_math(&polyline(tick)).map(|s| s.kind),
                Some("ROOT"),
                "{tick:?}"
            );
        }
        for root in [
            &[[0., 25.], [6., 22.], [14., 40.], [24., 0.], [70., 0.]][..],
            &[[0., 25.], [14., 40.], [24., 0.], [45., 0.]],
            &[[0., 25.], [14., 40.], [24., 1.], [60., 3.]],
        ] {
            assert_eq!(
                recognize_math(&polyline(root)).map(|s| s.kind),
                Some("ROOT"),
                "{root:?}"
            );
        }
    }

    /// User feedback, 2026-11-09: brackets turned into single lines when holding.
    #[test]
    fn single_hand_drawn_brackets_become_bracket_shapes() {
        for kind in [
            "PAREN_L",
            "PAREN_R",
            "BRACKET_L",
            "BRACKET_R",
            "BRACE_L",
            "BRACE_R",
        ] {
            let shape = recognize_math(&drawn(kind, 300.0, 100.0, 22.0, 80.0))
                .unwrap_or_else(|| panic!("{kind} nicht erkannt"));
            assert_eq!(shape.kind, kind);
            // Written from bottom to top works the same way.
            let mut up = drawn(kind, 300.0, 100.0, 22.0, 80.0);
            let reversed: Vec<f64> = up.chunks(3).rev().flatten().copied().collect();
            up = reversed;
            assert_eq!(
                recognize_math(&up).map(|s| s.kind),
                Some(kind),
                "{kind} rückwärts"
            );
        }
        // A plain bracket made of three lines stays a square bracket.
        let square = recognize_math(&polyline(&[
            [20.0, 0.0],
            [0.0, 0.0],
            [0.0, 70.0],
            [20.0, 70.0],
        ]));
        assert_eq!(square.map(|s| s.kind), Some("BRACKET_L"));
    }

    /// User report 2026-12-05: some round (curved) arrows became round brackets. A tall arc with a head, drawn in one
    /// stroke, looks like "(" with a jitter at its end.
    /// Median of the second differences: how much a stroke trembles between its corners.
    fn roughness(p: &[f64]) -> f64 {
        let points = evenly_spaced(p).unwrap();
        let mut bends: Vec<f64> = points
            .windows(3)
            .map(|w| {
                let [x, y] = [0, 1].map(|c| w[0][c] - 2.0 * w[1][c] + w[2][c]);
                x.hypot(y)
            })
            .collect();
        bends.sort_by(f64::total_cmp);
        bends[bends.len() / 2]
    }

    /// The same stroke with the tremor of a hand.
    fn trembling(p: &[f64]) -> Vec<f64> {
        let even = evenly_spaced(p).unwrap();
        let last = even.len() - 1;
        (even.iter().enumerate())
            .flat_map(|(i, q)| {
                let off = if i == 0 || i == last {
                    0.0
                } else {
                    [0.5, -0.3, 0.2, -0.6, 0.4][i % 5]
                };
                [q[0] + off, q[1] - 0.7 * off, q[2]]
            })
            .collect()
    }

    /// User wish 2027-01-02: recognized signs stay handwriting, only smoothed, like the roots of math mode.
    #[test]
    fn smoothed_signs_are_calmer_but_keep_their_place_size_and_kind() {
        let arc: Vec<[f64; 2]> = (0..=30)
            .map(|i| {
                let a = f64::from(i) / 30.0 * std::f64::consts::PI;
                [120.0 - 14.0 * a.sin(), 140.0 - 40.0 * a.cos()]
            })
            .collect();
        let square = [[116., 101.], [100., 100.], [101., 180.], [117., 179.]];
        let sigma = [
            [150., 100.],
            [100., 101.],
            [130., 130.],
            [101., 160.],
            [152., 161.],
        ];
        let root = [
            [100., 130.],
            [104., 126.],
            [112., 150.],
            [122., 101.],
            [180., 103.],
        ];
        for (kind, drawn) in [
            ("PAREN_L", polyline(&arc)),
            ("BRACKET_L", polyline(&square)),
            ("SUM", polyline(&sigma)),
            ("ROOT", polyline(&root)),
            ("INTEGRAL", drawn("INTEGRAL", 100., 100., 30., 80.)),
        ] {
            let hand = trembling(&drawn);
            let even = smooth_sign(&hand, kind);
            assert!(
                roughness(&even) < 0.4 * roughness(&hand),
                "{kind}: {} -> {}",
                roughness(&hand),
                roughness(&even)
            );
            let frame = |p: &[f64]| {
                let xy: Vec<Point> = p.as_chunks::<3>().0.iter().map(|q| [q[0], q[1]]).collect();
                bounds(&xy)
            };
            let (a, b) = (frame(&drawn), frame(&even));
            // A root gets the proportions of math mode, so its hook may move a little.
            let slack = if kind == "ROOT" { 8.0 } else { 3.0 };
            for (x, y) in [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)] {
                assert!((x - y).abs() < slack, "{kind}: {a:?} {b:?}");
            }
            assert_eq!(recognize_math(&even).map(|s| s.kind), Some(kind));
        }
    }

    #[test]
    fn a_flat_integral_keeps_its_bow_when_smoothed() {
        let flat: Vec<[f64; 2]> = (0..=40)
            .map(|i| {
                let t = f64::from(i) / 40.0;
                [
                    130.0 - 20.0 * t - 5.0 * (std::f64::consts::TAU * t).sin(),
                    100.0 + 80.0 * t,
                ]
            })
            .collect();
        let even = smooth_sign(&trembling(&polyline(&flat)), "INTEGRAL");
        let bow = even
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| geom::seg_dist(p[0], p[1], 130.0, 100.0, 110.0, 180.0))
            .fold(0.0, f64::max);
        assert!(bow > 4.0, "{bow}");
    }

    #[test]
    fn a_smoothed_square_bracket_has_level_arms_and_sharp_corners() {
        let hand = trembling(&polyline(&[
            [116., 103.],
            [100., 100.],
            [102., 180.],
            [117., 177.],
        ]));
        let even = smooth_sign(&hand, "BRACKET_L");
        let points = even.as_chunks::<3>().0;
        let near = |x: f64, y: f64| {
            points
                .iter()
                .map(|p| (p[0] - x).hypot(p[1] - y))
                .fold(f64::MAX, f64::min)
        };
        let (l, t) = points
            .iter()
            .fold((f64::MAX, f64::MAX), |m, p| (m.0.min(p[0]), m.1.min(p[1])));
        assert!(near(l, t) < 1.0, "the corner is not rounded off");
        assert!((points[0][1] - t).abs() < 1.0, "level arm");
    }

    #[test]
    fn a_tall_curved_arrow_is_not_taken_for_a_round_bracket() {
        for sign in [1.0_f64, -1.0] {
            let r = 160.0;
            let mut points: Vec<[f64; 2]> = (0..=40)
                .map(|i| {
                    let a = (-50.0 + 100.0 * i as f64 / 40.0).to_radians();
                    [500.0 - sign * r * a.cos(), 300.0 + r * a.sin()]
                })
                .collect();
            let tip = *points.last().unwrap();
            let before = points[points.len() - 4];
            let (dx, dy) = (tip[0] - before[0], tip[1] - before[1]);
            let len = dx.hypot(dy);
            let (dx, dy) = (dx / len, dy / len);
            let barb = |turn: f64| {
                let (s, c) = turn.to_radians().sin_cos();
                [
                    tip[0] - 16.0 * (dx * c - dy * s),
                    tip[1] - 16.0 * (dx * s + dy * c),
                ]
            };
            points.extend([barb(28.0), tip, barb(-28.0)]);
            let stroke = polyline(&points);
            assert!(recognize_math(&stroke).is_none(), "sign {sign}");
            assert_eq!(
                crate::shape_recognition::recognize_shape(&stroke).map(|s| s.kind),
                Some("CURVE_ARROW"),
                "sign {sign}"
            );
        }
    }

    #[test]
    fn letters_lines_and_shapes_are_not_taken_for_math_symbols() {
        let cases: [(&str, Vec<[f64; 2]>); 8] = [
            (
                "Kleiner-Zeichen",
                vec![[30.0, 0.0], [0.0, 40.0], [30.0, 80.0]],
            ),
            ("L", vec![[0.0, 0.0], [0.0, 70.0], [30.0, 70.0]]),
            (
                "Z",
                vec![[0.0, 0.0], [50.0, 0.0], [0.0, 60.0], [50.0, 60.0]],
            ),
            ("Schrägstrich", vec![[30.0, 0.0], [0.0, 90.0]]),
            (
                "Rechteck",
                vec![
                    [0.0, 0.0],
                    [60.0, 0.0],
                    [60.0, 40.0],
                    [0.0, 40.0],
                    [0.0, 0.0],
                ],
            ),
            (
                "J",
                vec![[20.0, 0.0], [20.0, 80.0], [12.0, 90.0], [2.0, 82.0]],
            ),
            (
                "Haken ohne Strich",
                vec![[0.0, 20.0], [12.0, 40.0], [30.0, 0.0]],
            ),
            ("V", vec![[0.0, 0.0], [25.0, 40.0], [50.0, 0.0]]),
        ];
        for (name, points) in cases {
            assert!(
                recognize_math(&polyline(&points)).is_none(),
                "{name} fälschlich erkannt"
            );
        }
        // Too small or invalid.
        assert!(recognize_math(&drawn("SUM", 0.0, 0.0, 8.0, 9.0)).is_none());
        assert!(recognize_math(&[f64::NAN; 18]).is_none());
    }
}
