//! How a sheet looks: template, line spacing, paper color and line color, in one piece. Paper pages keep it on the
//! page in `doc.json`, endless canvases in `endless.json`, the settings as the paper of new notebooks; every place
//! that creates, copies or changes paper goes through this type, so none of them loses a part of it.

use crate::endless::Config;
use crate::model::{DocMeta, Extra, PageRef};
use crate::paper::{self, PT_PER_MM};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Keys of a page in `doc.json` that belong to its paper (besides the template `tpl`).
pub const KEYS: [&str; 3] = ["sp", "paper", LINE];
/// Own line color, `"line": "#rrggbb"`. Older versions keep the entry and draw the color derived from the paper.
const LINE: &str = "line";
const WHITE: u32 = 0xFF_FFFF;

/// Line colors on offer (0xRRGGBB, name). Without an own color the lines follow the paper color.
pub const LINE_COLORS: [(u32, &str); 8] = [
    (0xC4D0DE, "Hellblau"),
    (0x7FA8E0, "Blau"),
    (0xBDBDBD, "Grau"),
    (0x6B7280, "Dunkelgrau"),
    (0x8CC5A2, "Grün"),
    (0xE7A0A0, "Rot"),
    (0xE8B97A, "Orange"),
    (0xB9A3E3, "Violett"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperLook {
    /// Template id (`paper::STYLES`).
    pub tpl: String,
    /// Line spacing in points, 0 = the template's default.
    pub spacing: f64,
    /// Paper color 0xRRGGBB, `None` = white.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<u32>,
    /// Line color 0xRRGGBB, `None` = derived from the paper color.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

impl Default for PaperLook {
    /// Lined paper as a new notebook has it without any choice.
    fn default() -> Self {
        Self {
            tpl: "LINED".into(),
            spacing: 0.0,
            paper: None,
            line: None,
        }
    }
}

impl PaperLook {
    /// Look of a paper page.
    pub fn of(page: &PageRef) -> Self {
        Self {
            tpl: page.tpl.clone(),
            spacing: crate::page_template::spacing(page),
            paper: crate::page_template::paper(page),
            line: line_color(page),
        }
    }

    /// Look of an endless canvas.
    pub fn of_canvas(config: &Config) -> Self {
        Self {
            tpl: config.bg.clone(),
            spacing: config.spacing,
            paper: config.paper,
            line: config.line,
        }
    }

    /// Spacing in millimeters, 0 = default.
    pub fn with_mm(mut self, mm: f64) -> Self {
        self.spacing = if mm > 0.0 { mm * PT_PER_MM } else { 0.0 };
        self
    }

    /// Checks all values so nothing broken gets into a notebook.
    pub fn check(&self) -> Result<(), String> {
        if !paper::known(&self.tpl) {
            return Err(format!("Unbekannte Papiervorlage „{}“.", self.tpl));
        }
        if !self.spacing.is_finite() || !(0.0..=200.0).contains(&self.spacing) {
            return Err("Ungültiger Linienabstand.".into());
        }
        if self.paper.is_some_and(|c| c > WHITE) {
            return Err("Ungültige Papierfarbe.".into());
        }
        if self.line.is_some_and(|c| c > WHITE) {
            return Err("Ungültige Linienfarbe.".into());
        }
        Ok(())
    }

    /// Does an endless canvas know the template?
    pub fn fits_canvas(&self) -> bool {
        crate::page_template::TEMPLATES.contains(&self.tpl.as_str())
    }

    /// Writes the look onto a page; what is not set disappears from it. Returns whether something changed.
    pub fn write(&self, page: &mut PageRef) -> bool {
        let before = (page.tpl.clone(), KEYS.map(|k| page.extra.get(k).cloned()));
        page.tpl = self.tpl.clone();
        let blank = self.tpl == "BLANK";
        put(
            &mut page.extra,
            "sp",
            (self.spacing > 0.0 && !blank).then(|| self.spacing.into()),
        );
        put(
            &mut page.extra,
            "paper",
            self.paper.filter(|&c| c != WHITE).map(color_value),
        );
        put(
            &mut page.extra,
            LINE,
            self.line.filter(|_| !blank).map(color_value),
        );
        before != (page.tpl.clone(), KEYS.map(|k| page.extra.get(k).cloned()))
    }

    /// The canvas `config` with this look; origin, frames and visibility stay.
    pub fn on_canvas(&self, mut config: Config) -> Result<Config, String> {
        self.check()?;
        if !self.fits_canvas() {
            return Err(format!("Unbekannte Papiervorlage „{}“.", self.tpl));
        }
        config.bg = self.tpl.clone();
        config.spacing = self.spacing;
        config.paper = self.paper.filter(|&c| c != WHITE);
        config.line = self.line;
        Ok(config)
    }
}

/// Own line color of a paper page.
pub fn line_color(page: &PageRef) -> Option<u32> {
    page.extra.get(LINE).and_then(parse_color)
}

/// Copies the paper keys from one page to another (inserted pages, the paper of the last notebook).
pub fn copy_keys(from: &Extra, to: &mut Extra) {
    for key in KEYS {
        if let Some(value) = from.get(key) {
            to.insert(key.into(), value.clone());
        }
    }
}

/// Gives pages `first..=last` (numbers from 0) the look. PDF pages and endless canvases keep theirs. Returns how many
/// pages changed.
pub fn set_range(
    meta: &mut DocMeta,
    first: usize,
    last: usize,
    look: &PaperLook,
) -> Result<usize, String> {
    look.check()?;
    let mut changed = 0;
    for (index, page) in meta.pages.iter_mut().enumerate() {
        let fixed = page.endless == Some(true) || page.extra.contains_key("src");
        if index >= first && index <= last && !fixed && look.write(page) {
            changed += 1;
        }
    }
    Ok(changed)
}

/// `"#rrggbb"` as a number.
pub(crate) fn parse_color(value: &Value) -> Option<u32> {
    let text = value.as_str()?.strip_prefix('#')?;
    (text.len() == 6)
        .then(|| u32::from_str_radix(text, 16).ok())
        .flatten()
}

pub(crate) fn color_value(color: u32) -> Value {
    format!("#{:06x}", color & WHITE).into()
}

fn put(extra: &mut Extra, key: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            extra.insert(key.into(), value);
        }
        None => {
            extra.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> PaperLook {
        PaperLook {
            tpl: "LINED".into(),
            paper: Some(0xFBF6E9),
            line: Some(0x7FA8E0),
            ..Default::default()
        }
        .with_mm(5.0)
    }

    #[test]
    fn a_page_keeps_every_part_and_forgets_what_is_taken_away() {
        let mut page =
            crate::page_template::paper_page("p", 595.0, 842.0, "GRID", 0.0, None).unwrap();
        page.extra.insert("later".into(), 1.into());
        assert!(look().write(&mut page));
        assert_eq!(PaperLook::of(&page), look());
        assert!(!look().write(&mut page), "nothing left to change");
        assert_eq!(page.extra["line"], "#7fa8e0");
        PaperLook::default().write(&mut page);
        assert_eq!(page.extra.len(), 1, "only the foreign entry is left");
    }

    #[test]
    fn a_canvas_round_trips_through_its_file() {
        let mut data = crate::endless::EndlessData::default();
        let config = look().on_canvas(Config::default()).unwrap();
        data.set_config("e", config).unwrap();
        let read = crate::endless::EndlessData::read(&data.write().unwrap()).unwrap();
        assert_eq!(PaperLook::of_canvas(&read.config("e")), look());
        // Without own values the file looks exactly as before the feature.
        data.set_config("e", Config::default()).unwrap();
        let text = String::from_utf8(data.write().unwrap()).unwrap();
        assert!(!text.contains("\"sp\"") && !text.contains("\"line\""));
    }

    #[test]
    fn broken_values_are_refused() {
        for bad in [
            PaperLook {
                tpl: "ETWAS".into(),
                ..look()
            },
            PaperLook {
                spacing: f64::NAN,
                ..look()
            },
            PaperLook {
                spacing: -1.0,
                ..look()
            },
            PaperLook {
                line: Some(0x1_000000),
                ..look()
            },
        ] {
            assert!(bad.check().is_err());
        }
        let music = PaperLook {
            tpl: "MUSIC".into(),
            ..look()
        };
        assert!(music.check().is_ok() && music.on_canvas(Config::default()).is_err());
    }
}
