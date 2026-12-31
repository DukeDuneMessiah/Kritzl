//! Pictures for the questions about the layout (`setup`, Settings › Anordnung). Every picture is a small Kritzl window
//! with readable names. What the question is about is drawn in full and framed, the rest steps back (user report
//! 2026-12-30: with only dashes and dots nobody could tell what a choice meant).

use crate::theme::{Theme, W, font};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use kritzl_core::settings::{Layout, SectionTabs, Settings, Switching};

/// The part of the window a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Tools,
    Options,
    Notebooks,
    Sections,
}

/// One answer: value, name, what it means in a sentence, and the settings its picture shows.
pub(crate) struct Answer<T> {
    pub value: T,
    pub label: &'static str,
    pub help: &'static str,
    pub shown: Settings,
}

/// The answers beside (or, where the room is narrow, below) one large picture. It shows the chosen answer, and the one
/// under the pointer while it is there (user report 2026-12-30: several small pictures were too small to read).
pub(crate) fn answers<T: PartialEq + Clone>(
    ui: &mut Ui,
    th: &Theme,
    part: Part,
    value: &mut T,
    options: &[Answer<T>],
) -> bool {
    let gap = 16.0;
    let room = ui.available_width();
    let beside = room >= 860.0;
    let list_w = if beside { 320.0 } else { room };
    let picture_w = if beside { room - list_w - gap } else { room };
    // The window keeps its real proportions: a small picture shows a small window, not tiny writing.
    let wide = (picture_w / 1.6).clamp(300.0, 540.0);
    let picture_h = if beside {
        // As high as the window allows without scrolling.
        (picture_w * 0.56).min((ui.ctx().content_rect().height() - 250.0).max(260.0))
    } else {
        190.0 * picture_w / wide
    };
    let shown = ui.scope_id().with(("setup_picture", part));
    let hovered = ui.data(|d| d.get_temp::<usize>(shown));
    let chosen = options.iter().position(|o| o.value == *value).unwrap_or(0);
    let current = hovered.filter(|i| *i < options.len()).unwrap_or(chosen);
    let (mut changed, mut over) = (false, None);
    let mut list = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        for (i, option) in options.iter().enumerate() {
            let on = *value == option.value;
            let response = answer(ui, th, option, on, list_w);
            if response.hovered() {
                over = Some(i);
            }
            if response.clicked() && !on {
                *value = option.value.clone();
                changed = true;
            }
        }
    };
    let picture = |ui: &mut Ui| {
        let (r, _) = ui.allocate_exact_size(vec2(picture_w, picture_h), Sense::hover());
        window(ui.painter(), r, wide, th, &options[current].shown, part);
    };
    if beside {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.vertical(|ui| list(ui));
            picture(ui);
        });
    } else {
        picture(ui);
        ui.add_space(12.0);
        list(ui);
    }
    if over != hovered {
        ui.data_mut(|d| match over {
            Some(i) => {
                d.insert_temp(shown, i);
            }
            None => d.remove::<usize>(shown),
        });
        ui.ctx().request_repaint();
    }
    changed
}

/// One answer: radio button, name and what it means.
fn answer<T>(ui: &mut Ui, th: &Theme, option: &Answer<T>, on: bool, w: f32) -> egui::Response {
    let pad = 14.0;
    let text = ui.painter().layout(
        crate::i18n::tx(option.help),
        font(13.0, W::Medium),
        th.muted,
        w - 2.0 * pad - 24.0,
    );
    let (rect, response) =
        ui.allocate_exact_size(vec2(w, 38.0 + text.size().y + pad), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::RadioButton,
            ui.is_enabled(),
            on,
            crate::i18n::tx(option.label),
        )
    });
    let p = ui.painter();
    let stroke = if on {
        Stroke::new(2.0, th.acc)
    } else if response.hovered() || response.has_focus() {
        Stroke::new(1.5, th.muted)
    } else {
        Stroke::new(1.0, th.line2)
    };
    let fill = if on { th.accc } else { th.surface };
    p.rect(
        rect,
        CornerRadius::same(12),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    let dot = rect.min + vec2(pad + 7.0, 22.0);
    let ring = Stroke::new(1.6, if on { th.acc } else { th.muted });
    p.circle_stroke(dot, 7.0, ring);
    if on {
        p.circle_filled(dot, 3.8, th.acc);
    }
    p.text(
        dot + vec2(17.0, 0.0),
        Align2::LEFT_CENTER,
        crate::i18n::tx(option.label),
        font(15.0, W::Semi),
        th.ink,
    );
    p.galley(rect.min + vec2(pad + 24.0, 38.0), text, th.muted);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Draws in the units of the small window, scaled to the picture.
struct Pen<'a> {
    p: Painter,
    at: Pos2,
    scale: f32,
    th: &'a Theme,
}

impl Pen<'_> {
    fn pos(&self, x: f32, y: f32) -> Pos2 {
        self.at + vec2(x, y) * self.scale
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pos(x, y), vec2(w, h) * self.scale)
    }

    fn fill(&self, x: f32, y: f32, w: f32, h: f32, round: f32, color: Color32) {
        let round = CornerRadius::same((round * self.scale) as u8);
        self.p.rect_filled(self.rect(x, y, w, h), round, color);
    }

    fn frame(&self, x: f32, y: f32, w: f32, h: f32, round: f32, color: Color32) {
        self.p.rect_stroke(
            self.rect(x, y, w, h),
            CornerRadius::same((round * self.scale) as u8),
            Stroke::new(self.scale.max(1.0), color),
            StrokeKind::Inside,
        );
    }

    fn line(&self, points: &[(f32, f32)], width: f32, color: Color32) {
        let points = points.iter().map(|(x, y)| self.pos(*x, *y)).collect();
        self.p
            .add(Shape::line(points, Stroke::new(width * self.scale, color)));
    }

    /// Text at its left middle; returns its width.
    fn text(&self, x: f32, y: f32, text: &str, strong: bool, color: Color32) -> f32 {
        let r = self.p.text(
            self.pos(x, y),
            Align2::LEFT_CENTER,
            crate::i18n::tx(text),
            font(TEXT * self.scale, if strong { W::Semi } else { W::Medium }),
            color,
        );
        r.width() / self.scale
    }

    fn text_width(&self, text: &str, strong: bool) -> f32 {
        let galley = self.p.layout_no_wrap(
            crate::i18n::tx(text),
            font(TEXT * self.scale, if strong { W::Semi } else { W::Medium }),
            self.th.ink,
        );
        galley.size().x / self.scale
    }

    /// A pen standing in the bar, tip up.
    fn stylus(&self, x: f32, top: f32, h: f32, ink: Color32) {
        let body = self.th.ink.gamma_multiply(0.75);
        self.p.add(Shape::convex_polygon(
            vec![
                self.pos(x + 4.5, top),
                self.pos(x + 9.0, top + 9.0),
                self.pos(x, top + 9.0),
            ],
            ink,
            Stroke::NONE,
        ));
        self.fill(x, top + 9.0, 9.0, h - 9.0, 0.0, body);
        self.fill(x, top + 13.0, 9.0, 4.0, 0.0, ink);
    }

    fn shadow(&self, x: f32, y: f32, w: f32, h: f32, round: f32) {
        let shadow = egui::epaint::Shadow {
            offset: [0, (3.0 * self.scale) as i8],
            blur: (10.0 * self.scale) as u8,
            spread: 0,
            color: Color32::from_black_alpha(if self.th.dark { 110 } else { 45 }),
        };
        let round = CornerRadius::same((round * self.scale) as u8);
        self.p.add(shadow.as_shape(self.rect(x, y, w, h), round));
    }

    /// Mouse pointer with its tip at the point.
    fn pointer(&self, x: f32, y: f32) {
        let outline = [
            (0.0, 0.0),
            (0.0, 14.0),
            (3.4, 11.0),
            (5.8, 16.2),
            (8.0, 15.2),
            (5.7, 10.2),
            (10.2, 10.0),
        ];
        let points: Vec<_> = outline
            .iter()
            .map(|(dx, dy)| self.pos(x + dx, y + dy))
            .collect();
        // The outline is not convex: head and tail are filled separately.
        self.p.add(Shape::convex_polygon(
            vec![points[0], points[1], points[6]],
            self.th.ink,
            Stroke::NONE,
        ));
        self.p.add(Shape::convex_polygon(
            vec![points[2], points[3], points[4], points[5]],
            self.th.ink,
            Stroke::NONE,
        ));
        self.p.add(Shape::closed_line(
            points,
            Stroke::new(1.1 * self.scale, self.th.surface),
        ));
    }

    /// Eraser, lasso, text and shapes.
    fn icon(&self, x: f32, y: f32, i: usize) {
        let ink = self.th.ink;
        match i {
            0 => {
                let color = self.th.err.gamma_multiply(0.65);
                self.fill(x - 5.0, y - 7.0, 10.0, 14.0, 2.5, color);
                self.fill(x - 5.0, y + 1.0, 10.0, 6.0, 2.0, ink.gamma_multiply(0.6));
            }
            1 => {
                let stroke = Stroke::new(1.5 * self.scale, ink);
                let r = 6.0 * self.scale;
                self.p.circle_stroke(self.pos(x, y - 1.0), r, stroke);
                self.line(&[(x + 2.5, y + 4.5), (x + 6.0, y + 8.5)], 1.5, ink);
            }
            2 => {
                self.line(&[(x - 5.5, y - 6.0), (x + 5.5, y - 6.0)], 1.8, ink);
                self.line(&[(x, y - 6.0), (x, y + 7.0)], 1.8, ink);
            }
            _ => {
                self.shape(x - 2.5, y - 2.5, 0, ink);
                self.shape(x + 2.5, y + 2.5, 2, ink);
            }
        }
    }

    /// Circle, line, rectangle and triangle, like the shape buttons.
    fn shape(&self, x: f32, y: f32, i: usize, color: Color32) {
        let r = 5.0;
        match i % 4 {
            0 => {
                let stroke = Stroke::new(1.3 * self.scale, color);
                self.p.circle_stroke(self.pos(x, y), r * self.scale, stroke);
            }
            1 => self.line(&[(x - r, y + r), (x + r, y - r)], 1.3, color),
            2 => self.frame(x - r, y - 4.2, 2.0 * r, 8.4, 0.0, color),
            _ => self.line(
                &[(x, y - r), (x + r, y + 4.2), (x - r, y + 4.2), (x, y - r)],
                1.3,
                color,
            ),
        }
    }
}

const TEXT: f32 = 11.0;
/// Height of the header bar.
const HEAD: f32 = 34.0;
const SECTIONS: [&str; 4] = ["Zeichnen", "Einfügen", "Seite", "Lernen"];
const NOTEBOOKS: [&str; 4] = ["Mathe", "Physik", "Chemie", "Biologie"];

/// A Kritzl window `w` units wide with the arrangement of `s`, drawn into `r`.
fn window(painter: &Painter, r: Rect, w: f32, th: &Theme, s: &Settings, part: Part) {
    let scale = r.width() / w;
    let h = r.height() / scale;
    let outer = CornerRadius::same(12);
    painter.rect_filled(r, outer, th.head);
    let inside = painter.with_clip_rect(painter.clip_rect().intersect(r.shrink(1.0)));
    let pen = |on: bool| {
        let mut p = inside.clone();
        if !on {
            p.multiply_opacity(0.4);
        }
        Pen {
            p,
            at: r.min,
            scale,
            th,
        }
    };
    let base = pen(true);
    let (layout, switching) = (s.layout(), s.switching());
    let side = if switching == Switching::Sections {
        200.0_f32.min(w * 0.52)
    } else {
        0.0
    };
    base.p.rect_filled(
        base.rect(0.0, HEAD, w, h - HEAD),
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 12,
            se: 12,
        },
        th.bg,
    );
    let mut marks: Vec<Rect> = Vec::new();

    // The floating bar lies over the page, so the page comes first.
    let top = HEAD
        + match layout {
            Layout::Ribbon => 44.0,
            Layout::Classic => 36.0,
            Layout::Simplified => 10.0,
        };
    page(&pen(false), &base, side, w, h, top);
    let bar = tools(&pen(part == Part::Tools), s, (side, w, h), part, &mut marks);
    if part == Part::Options {
        options(&base, s, &bar, (side, w), &mut marks);
    }

    // ---------------- Header bar: sections and notebooks
    let ribbon = layout != Layout::Classic;
    let sections = pen(part == Part::Sections);
    // Names where there is room for them next to the notebooks; the question about the sections always shows them.
    // In the middle they would leave no room for the tabs the question about the notebooks is about.
    let tight = part == Part::Notebooks && s.section_tabs() == SectionTabs::Center;
    let named = part == Part::Sections || (w >= 500.0 && !tight);
    let widths = SECTIONS.map(|t| {
        if named {
            sections.text_width(t, true) + 16.0
        } else {
            20.0
        }
    });
    let total: f32 = widths.iter().sum();
    let left = match s.section_tabs() {
        SectionTabs::Left => 10.0,
        SectionTabs::Center if tight => (w - total) / 2.0 + w * 0.18,
        SectionTabs::Center => (w - total) / 2.0,
        SectionTabs::Right => w - 10.0 - total,
    };
    let (mut from, mut to) = (10.0, w - 10.0);
    if ribbon {
        if s.section_tabs() == SectionTabs::Left {
            from = left + total + 14.0;
        } else {
            to = left - 10.0;
        }
        section_tabs(&sections, left, &widths, named);
        if part == Part::Sections {
            marks.push(sections.rect(left - 4.0, 4.0, total + 8.0, HEAD - 8.0));
        }
    }
    let asked = part == Part::Notebooks;
    notebooks(
        &pen(asked),
        switching,
        (from, to, side, h),
        asked,
        &mut marks,
    );

    // Frame around what the question is about.
    for mark in marks {
        let round = CornerRadius::same((mark.height() / 2.0).min(8.0 * scale) as u8);
        let mark = mark.intersect(r.shrink(2.0));
        base.p.rect_stroke(
            mark,
            round,
            Stroke::new((1.8 * scale).clamp(2.0, 3.0), th.acc),
            StrokeKind::Middle,
        );
    }
    painter.rect_stroke(r, outer, Stroke::new(1.0, th.line2), StrokeKind::Inside);
}

fn section_tabs(pen: &Pen, left: f32, widths: &[f32], named: bool) {
    let th = pen.th;
    let mut x = left;
    for (i, (text, w)) in SECTIONS.iter().zip(widths).enumerate() {
        if i == 0 {
            pen.fill(x, 8.0, *w, HEAD - 16.0, 9.0, th.acc);
        }
        let color = if i == 0 { th.onacc } else { th.ink };
        if named {
            let inset = (w - pen.text_width(text, i == 0)) / 2.0;
            pen.text(x + inset, HEAD / 2.0, text, i == 0, color);
        } else {
            pen.fill(x + 4.0, HEAD / 2.0 - 1.0, w - 8.0, 2.0, 1.0, color);
        }
        x += w;
    }
}

/// Color of a notebook, as its dot in tabs and lists.
fn notebook_color(th: &Theme, i: usize) -> Color32 {
    [th.err, th.acc, th.add, th.star][i % 4]
}

/// Notebooks: tabs in the header bar, the side list or only the name with its menu.
fn notebooks(
    pen: &Pen,
    switching: Switching,
    (from, to, side, h): (f32, f32, f32, f32),
    asked: bool,
    marks: &mut Vec<Rect>,
) {
    let th = pen.th;
    let mid = HEAD / 2.0;
    let dot = |x: f32, y: f32, i: usize| {
        let radius = 3.2 * pen.scale;
        pen.p
            .circle_filled(pen.pos(x, y), radius, notebook_color(th, i));
    };
    match switching {
        Switching::Open | Switching::Folder => {
            let folder = switching == Switching::Folder;
            let mut x = from;
            // Of the notebooks in the folder only those opened, or all of them.
            for (i, name) in NOTEBOOKS
                .iter()
                .enumerate()
                .take(if folder { 4 } else { 2 })
            {
                let w = 26.0 + pen.text_width(name, i == 0) + if folder { 0.0 } else { 14.0 };
                if x + w > to {
                    break;
                }
                // Tabs grow out of the page below, like in a browser.
                pen.p.rect_filled(
                    pen.rect(x, 6.0, w, HEAD - 6.0),
                    CornerRadius {
                        nw: (7.0 * pen.scale) as u8,
                        ne: (7.0 * pen.scale) as u8,
                        sw: 0,
                        se: 0,
                    },
                    if i == 0 { th.surface } else { th.line },
                );
                dot(x + 11.0, mid + 3.0, i);
                pen.text(x + 18.0, mid + 3.0, name, i == 0, th.ink);
                if !folder {
                    let (cx, cy) = (x + w - 11.0, mid + 3.0);
                    for slope in [-1.0, 1.0] {
                        let ends = [(cx - 3.0, cy - 3.0 * slope), (cx + 3.0, cy + 3.0 * slope)];
                        pen.line(&ends, 1.2, th.muted);
                    }
                }
                x += w + 3.0;
            }
            if asked {
                marks.push(pen.rect(from - 4.0, 3.0, x - from + 5.0, HEAD - 2.0));
            }
        }
        Switching::Sections => {
            pen.fill(0.0, HEAD, side, h - HEAD, 0.0, th.surface);
            let half = side / 2.0;
            let pages = ["Einleitung", "Übungen", "Prüfung"];
            for (x, title) in [(0.0, "Hefte"), (half, "Seiten")] {
                pen.text(x + 9.0, HEAD + 15.0, title, false, th.muted);
            }
            for (i, name) in NOTEBOOKS.iter().enumerate() {
                let y = HEAD + 38.0 + i as f32 * 25.0;
                if i == 0 {
                    pen.fill(4.0, y - 11.0, half - 8.0, 22.0, 5.0, th.accc);
                }
                dot(13.0, y, i);
                pen.text(21.0, y, name, i == 0, th.ink);
                if let Some(page) = pages.get(i) {
                    if i == 1 {
                        pen.fill(half + 4.0, y - 11.0, half - 8.0, 22.0, 5.0, th.accc);
                    }
                    pen.text(half + 10.0, y, page, i == 1, th.ink);
                }
            }
            for x in [half, side] {
                pen.line(&[(x, HEAD), (x, h)], 1.0, th.line2);
            }
            if asked {
                marks.push(pen.rect(0.0, HEAD, side, h - HEAD));
            }
        }
        Switching::Hidden => {
            dot(from + 6.0, mid, 0);
            let w = 14.0 + pen.text(from + 14.0, mid, "Mathe", true, th.ink);
            let c = from + w + 9.0;
            let arrow = [(c - 3.0, mid - 1.5), (c, mid + 1.5), (c + 3.0, mid - 1.5)];
            pen.line(&arrow, 1.4, th.ink);
            if !asked {
                return;
            }
            marks.push(pen.rect(from - 5.0, 5.0, w + 23.0, HEAD - 10.0));
            // The menu behind the name, open.
            let (x, y, mw) = (from - 5.0, HEAD + 3.0, 118.0);
            let mh = 12.0 + NOTEBOOKS.len() as f32 * 24.0;
            pen.shadow(x, y, mw, mh, 8.0);
            pen.fill(x, y, mw, mh, 8.0, th.surface);
            pen.frame(x, y, mw, mh, 8.0, th.line2);
            for (i, name) in NOTEBOOKS.iter().enumerate() {
                let row = y + 18.0 + i as f32 * 24.0;
                if i == 1 {
                    pen.fill(x + 4.0, row - 11.0, mw - 8.0, 22.0, 5.0, th.accc);
                }
                dot(x + 14.0, row, i);
                pen.text(x + 24.0, row, name, i == 0, th.ink);
            }
            pen.pointer(x + 84.0, y + 40.0);
        }
    }
}

/// Middle of the bar with the tools, and the button whose options the pictures show.
struct Bar {
    button: Pos2,
    middle: f32,
}

fn tools(
    pen: &Pen,
    s: &Settings,
    (side, w, h): (f32, f32, f32),
    part: Part,
    marks: &mut Vec<Rect>,
) -> Bar {
    let th = pen.th;
    let inks = [th.ink, th.err, th.acc, th.add, th.star];
    let (body, middle) = (w - side, side + (w - side) / 2.0);
    let mut mark = |x: f32, y: f32, w: f32, h: f32| {
        if part == Part::Tools {
            marks.push(pen.rect(x, y, w, h));
        }
    };
    let button = match s.layout() {
        Layout::Ribbon => {
            pen.fill(side, HEAD, body, 44.0, 0.0, th.toolbar);
            for (i, ink) in inks.iter().enumerate() {
                pen.stylus(side + 16.0 + i as f32 * 16.0, HEAD + 8.0, 36.0, *ink);
            }
            let x = side + 114.0;
            for i in 0..4 {
                pen.icon(x + i as f32 * 25.0, HEAD + 22.0, i);
            }
            mark(side + 2.0, HEAD + 2.0, body - 4.0, 40.0);
            pos2(x + 75.0, HEAD + 22.0)
        }
        Layout::Classic => {
            pen.fill(side, HEAD, body, 36.0, 0.0, th.toolbar);
            let y = HEAD + 18.0;
            pen.stylus(side + 16.0, HEAD + 6.0, 25.0, th.ink);
            pen.stylus(side + 38.0, HEAD + 6.0, 25.0, th.star);
            let x = side + 68.0;
            for i in 0..4 {
                pen.icon(x + i as f32 * 25.0, y, i);
            }
            mark(side + 2.0, HEAD + 2.0, body - 4.0, 32.0);
            // Favourite pens at the edge of the page.
            let (top, high) = (HEAD + 46.0, 108.0_f32.min(h - HEAD - 54.0));
            pen.fill(side + 8.0, top, 24.0, high, 11.0, th.toolbar);
            pen.frame(side + 8.0, top, 24.0, high, 11.0, th.line2);
            for (i, ink) in inks.iter().enumerate() {
                let c = pen.pos(side + 20.0, top + 14.0 + i as f32 * (high - 28.0) / 4.0);
                pen.p.circle_filled(c, 5.6 * pen.scale, *ink);
            }
            mark(side + 4.0, top - 4.0, 32.0, high + 8.0);
            pos2(x + 75.0, y)
        }
        Layout::Simplified => {
            let (wide, y) = (176.0, HEAD + 10.0);
            let x = middle - wide / 2.0;
            pen.shadow(x, y, wide, 36.0, 10.0);
            pen.fill(x, y, wide, 36.0, 10.0, th.toolbar);
            pen.frame(x, y, wide, 36.0, 10.0, th.line2);
            for (i, ink) in inks.iter().take(3).enumerate() {
                pen.stylus(x + 14.0 + i as f32 * 16.0, y + 7.0, 27.0, *ink);
            }
            for i in 0..4 {
                pen.icon(x + 78.0 + i as f32 * 25.0, y + 18.0, i);
            }
            mark(x - 4.0, y - 4.0, wide + 8.0, 44.0);
            pos2(x + 153.0, y + 18.0)
        }
    };
    Bar { button, middle }
}

/// Page with some handwriting.
fn page(faint: &Pen, base: &Pen, side: f32, w: f32, h: f32, top: f32) {
    let th = base.th;
    let (body, y) = (w - side, top + 14.0);
    let (x, wide) = (side + body * 0.13, body * 0.74);
    base.fill(x, y, wide, h - y + 20.0, 4.0, th.surface);
    let mut row = y + 26.0;
    while row < h {
        faint.line(&[(x, row), (x + wide, row)], 0.8, th.line2);
        row += 20.0;
    }
    // Below the place where the row or window with the options opens.
    for (n, text) in ["Ableitungen", "f(x) = x² + 3x", "f'(x) = 2x + 3"]
        .iter()
        .enumerate()
    {
        let line = y + 26.0 + 20.0 * (4 + 2 * n) as f32;
        if line < h {
            base.p.text(
                base.pos(x + wide * 0.08, line + 1.5),
                Align2::LEFT_BOTTOM,
                crate::i18n::tx(text),
                egui::FontId::new(19.0 * base.scale, egui::FontFamily::Name("hand".into())),
                th.acc.gamma_multiply(0.75),
            );
        }
    }
}

/// Options of the chosen tool: a row over the page, or a window at the button.
fn options(pen: &Pen, s: &Settings, bar: &Bar, (side, w): (f32, f32), marks: &mut Vec<Rect>) {
    let th = pen.th;
    let inks = [th.ink, th.err, th.acc, th.add];
    let (bx, by) = (bar.button.x, bar.button.y);
    pen.fill(bx - 13.0, by - 13.0, 26.0, 26.0, 7.0, th.accc);
    pen.icon(bx, by, 3);
    // The bar floats over the page in the simplified layout.
    let below = by
        + if s.layout() == Layout::Simplified {
            25.0
        } else {
            28.0
        };
    let color = |i: usize| if i == 0 { th.acc } else { th.ink };
    if s.tool_row() {
        let (wide, high) = (212.0, 34.0);
        let x = (bar.middle - wide / 2.0).max(side + 4.0);
        pen.shadow(x, below, wide, high, 17.0);
        pen.fill(x, below, wide, high, 17.0, th.surface);
        for i in 0..4 {
            pen.shape(x + 24.0 + i as f32 * 27.0, below + high / 2.0, i, color(i));
        }
        pen.line(
            &[(x + 128.0, below + 8.0), (x + 128.0, below + 26.0)],
            1.0,
            th.line2,
        );
        for (i, ink) in inks.iter().take(3).enumerate() {
            let c = pen.pos(x + 147.0 + i as f32 * 22.0, below + high / 2.0);
            pen.p.circle_filled(c, 6.4 * pen.scale, *ink);
        }
        marks.push(pen.rect(x, below, wide, high));
    } else {
        let (wide, high) = (126.0, 98.0);
        let x = (bx - 40.0).min(w - wide - 8.0);
        pen.shadow(x, below, wide, high, 10.0);
        pen.fill(x, below, wide, high, 10.0, th.surface);
        for i in 0..8 {
            let (col, row) = ((i % 4) as f32, (i / 4) as f32);
            pen.shape(
                x + 22.0 + col * 27.0,
                below + 20.0 + row * 26.0,
                i,
                color(i),
            );
        }
        for (i, ink) in inks.iter().enumerate() {
            let c = pen.pos(x + 22.0 + i as f32 * 27.0, below + 77.0);
            pen.p.circle_filled(c, 6.4 * pen.scale, *ink);
        }
        marks.push(pen.rect(x, below, wide, high));
    }
    // The pointer that chose the tool.
    pen.pointer(bx + 4.0, by + 3.0);
}
