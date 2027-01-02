//! Tool row of the "Goodnotes-Stil" (Goodnotes style, user request 2026-11-30): with a pen, the marker or the eraser
//! chosen, a second row offers three presets next to each other and the colors. Pen, color and preset are chosen
//! independently: switching the pen keeps color and preset, a color keeps the preset, a preset keeps the color.
//!
//! All pens share one color and one set of three presets (width, stroke type, stabilizer and prediction); the marker
//! has its own three widths and writing-aid values and the eraser its own three sizes. Stored in the settings
//! (`toolBar`).

use crate::pen_presets::{clamp_prediction_ms, SMOOTH_MAX};

/// One of the three pen presets: width, stroke type (0 solid, 1 dashed, 2 dotted, 3 dash-dot) and the optional
/// per-preset writing aids. `smooth`/`predict_ms` of `None` follow the legacy global writing-aid defaults.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PenSlot {
    pub w: f64,
    #[serde(default)]
    pub dash: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predict_ms: Option<u32>,
}

fn all_none_u8(values: &[Option<u8>; 3]) -> bool {
    values.iter().all(Option::is_none)
}

fn all_none_u32(values: &[Option<u32>; 3]) -> bool {
    values.iter().all(Option::is_none)
}

/// The presets of the tool row and which one is chosen for each tool.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ToolBarPresets {
    pub pen: [PenSlot; 3],
    pub marker: [f64; 3],
    pub eraser: [f64; 3],
    #[serde(skip_serializing_if = "all_none_u8")]
    pub marker_smooth: [Option<u8>; 3],
    #[serde(skip_serializing_if = "all_none_u32")]
    pub marker_predict_ms: [Option<u32>; 3],
    pub pen_slot: usize,
    pub marker_slot: usize,
    pub eraser_slot: usize,
}

impl Default for ToolBarPresets {
    fn default() -> Self {
        let solid = |w| PenSlot {
            w,
            dash: 0,
            smooth: None,
            predict_ms: None,
        };
        ToolBarPresets {
            pen: [solid(0.75), solid(1.5), solid(3.0)],
            marker: [8.0, 14.0, 24.0],
            eraser: [5.0, 12.0, 30.0],
            marker_smooth: [None; 3],
            marker_predict_ms: [None; 3],
            pen_slot: 1,
            marker_slot: 1,
            eraser_slot: 1,
        }
    }
}

/// Width range of the pen presets (page points), as the pen menu offers it.
pub const PEN_RANGE: (f64, f64) = (0.25, 16.0);
/// Width range of the marker presets.
pub const MARKER_RANGE: (f64, f64) = (1.0, 40.0);
/// Radius range of the eraser presets.
pub const ERASER_RANGE: (f64, f64) = (3.0, 40.0);

fn clamp(v: f64, (lo, hi): (f64, f64), fallback: f64) -> f64 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

impl ToolBarPresets {
    /// Brings stored values into range (after reading the settings): widths in their range, valid stroke types and
    /// slots 0–2.
    pub fn sanitize(&mut self) {
        let default = ToolBarPresets::default();
        for (slot, fallback) in self.pen.iter_mut().zip(default.pen) {
            slot.w = clamp(slot.w, PEN_RANGE, fallback.w);
            if !(0..=3).contains(&slot.dash) {
                slot.dash = 0;
            }
            slot.smooth = slot.smooth.map(|value| value.min(SMOOTH_MAX));
            slot.predict_ms = slot.predict_ms.map(clamp_prediction_ms);
        }
        for (w, fallback) in self.marker.iter_mut().zip(default.marker) {
            *w = clamp(*w, MARKER_RANGE, fallback);
        }
        for (r, fallback) in self.eraser.iter_mut().zip(default.eraser) {
            *r = clamp(*r, ERASER_RANGE, fallback);
        }
        for value in &mut self.marker_smooth {
            *value = value.map(|v| v.min(SMOOTH_MAX));
        }
        for value in &mut self.marker_predict_ms {
            *value = value.map(clamp_prediction_ms);
        }
        for slot in [
            &mut self.pen_slot,
            &mut self.marker_slot,
            &mut self.eraser_slot,
        ] {
            *slot = (*slot).min(2);
        }
    }

    /// The chosen pen preset.
    pub fn pen(&self) -> PenSlot {
        self.pen[self.pen_slot.min(2)]
    }

    pub fn marker(&self) -> f64 {
        self.marker[self.marker_slot.min(2)]
    }

    pub fn eraser(&self) -> f64 {
        self.eraser[self.eraser_slot.min(2)]
    }

    /// Changes the width of the chosen pen preset (slider in its menu), kept in range.
    pub fn set_pen_width(&mut self, w: f64) {
        let slot = self.pen_slot.min(2);
        self.pen[slot].w = clamp(w, PEN_RANGE, self.pen[slot].w);
    }

    pub fn set_pen_dash(&mut self, dash: i64) {
        let slot = self.pen_slot.min(2);
        self.pen[slot].dash = if (0..=3).contains(&dash) { dash } else { 0 };
    }

    /// Stabilizer percent of the chosen pen preset; `None` follows the legacy default.
    pub fn pen_smooth(&self) -> Option<u8> {
        self.pen[self.pen_slot.min(2)].smooth
    }

    pub fn set_pen_smooth(&mut self, percent: u8) {
        let slot = self.pen_slot.min(2);
        self.pen[slot].smooth = Some(percent.min(SMOOTH_MAX));
    }

    /// Prediction time in ms of the chosen pen preset; `None` follows the legacy default.
    pub fn pen_predict_ms(&self) -> Option<u32> {
        self.pen[self.pen_slot.min(2)].predict_ms
    }

    pub fn set_pen_predict_ms(&mut self, ms: u32) {
        let slot = self.pen_slot.min(2);
        self.pen[slot].predict_ms = Some(clamp_prediction_ms(ms));
    }

    pub fn marker_smooth(&self) -> Option<u8> {
        self.marker_smooth[self.marker_slot.min(2)]
    }

    pub fn set_marker_smooth(&mut self, percent: u8) {
        let slot = self.marker_slot.min(2);
        self.marker_smooth[slot] = Some(percent.min(SMOOTH_MAX));
    }

    pub fn marker_predict_ms(&self) -> Option<u32> {
        self.marker_predict_ms[self.marker_slot.min(2)]
    }

    pub fn set_marker_predict_ms(&mut self, ms: u32) {
        let slot = self.marker_slot.min(2);
        self.marker_predict_ms[slot] = Some(clamp_prediction_ms(ms));
    }

    pub fn set_marker_width(&mut self, w: f64) {
        let slot = self.marker_slot.min(2);
        self.marker[slot] = clamp(w, MARKER_RANGE, self.marker[slot]);
    }

    pub fn set_eraser_size(&mut self, r: f64) {
        let slot = self.eraser_slot.min(2);
        self.eraser[slot] = clamp(r, ERASER_RANGE, self.eraser[slot]);
    }
}

/// Position 0–1 of a width on a slider over `range`, logarithmic (thin widths get room, like the width steps).
pub fn slider_position(w: f64, (lo, hi): (f64, f64)) -> f64 {
    ((w.clamp(lo, hi) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
}

/// Width at slider position `t` (0–1) over `range`, rounded to steps of 0.25 (below 4) or 0.5.
pub fn slider_width(t: f64, (lo, hi): (f64, f64)) -> f64 {
    let w = lo * (hi / lo).powf(t.clamp(0.0, 1.0));
    let step = if w < 4.0 { 0.25 } else { 0.5 };
    ((w / step).round() * step).clamp(lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pen_presets::PREDICT_MAX_MS;

    #[test]
    fn defaults_are_three_growing_presets_with_the_middle_one_chosen() {
        let p = ToolBarPresets::default();
        assert!(p.pen[0].w < p.pen[1].w && p.pen[1].w < p.pen[2].w);
        assert_eq!(p.marker(), 14.0, "the marker's usual width");
        assert_eq!(p.pen().w, 1.5);
    }

    #[test]
    fn sanitize_repairs_stored_values() {
        let mut p: ToolBarPresets = serde_json::from_str(
            r#"{"pen":[{"w":-1},{"w":2,"dash":9},{"w":99}],"marker":[1,14,1e9],"penSlot":7}"#,
        )
        .unwrap();
        p.sanitize();
        assert_eq!(p.pen[0].w, PEN_RANGE.0);
        assert_eq!(p.pen[1].dash, 0);
        assert_eq!(p.pen[2].w, PEN_RANGE.1);
        assert_eq!(p.marker, [MARKER_RANGE.0, 14.0, MARKER_RANGE.1]);
        assert_eq!(p.pen_slot, 2);
        assert_eq!(
            p.eraser,
            ToolBarPresets::default().eraser,
            "missing: defaults"
        );
    }

    #[test]
    fn changing_the_chosen_preset_keeps_the_others() {
        let mut p = ToolBarPresets {
            pen_slot: 2,
            ..Default::default()
        };
        p.set_pen_width(6.0);
        p.set_pen_dash(2);
        assert_eq!(
            p.pen[2],
            PenSlot {
                w: 6.0,
                dash: 2,
                smooth: None,
                predict_ms: None,
            }
        );
        assert_eq!(p.pen[0], ToolBarPresets::default().pen[0]);
        p.set_marker_width(500.0);
        assert_eq!(p.marker(), MARKER_RANGE.1);
        p.eraser_slot = 0;
        p.set_eraser_size(f64::NAN);
        assert_eq!(p.eraser(), ToolBarPresets::default().eraser[0]);
    }

    #[test]
    fn per_slot_writing_aids_are_kept_and_clamped() {
        let mut p = ToolBarPresets::default();
        assert_eq!((p.pen_smooth(), p.pen_predict_ms()), (None, None));
        p.set_pen_smooth(40);
        p.set_pen_predict_ms(55);
        assert_eq!(p.pen_smooth(), Some(40));
        assert_eq!(p.pen_predict_ms(), Some(55));
        p.pen_slot = 0;
        assert_eq!((p.pen_smooth(), p.pen_predict_ms()), (None, None));
        p.set_pen_smooth(0);
        p.set_pen_predict_ms(0);
        assert_eq!((p.pen_smooth(), p.pen_predict_ms()), (Some(0), Some(0)));
        p.set_marker_smooth(200);
        p.set_marker_predict_ms(200);
        assert_eq!(p.marker_smooth(), Some(SMOOTH_MAX));
        assert_eq!(p.marker_predict_ms(), Some(PREDICT_MAX_MS));
        p.marker_slot = 2;
        assert_eq!((p.marker_smooth(), p.marker_predict_ms()), (None, None));
        // Old settings without the fields still load; out-of-range stored values are sanitized.
        let mut old: ToolBarPresets =
            serde_json::from_str(r#"{"pen":[{"w":1},{"w":2,"dash":1},{"w":3}]}"#).unwrap();
        old.sanitize();
        assert_eq!(old.pen[1].smooth, None);
        assert_eq!(old.marker_smooth, [None; 3]);
        let mut broken: ToolBarPresets = serde_json::from_str(
            r#"{"pen":[{"w":1,"smooth":150,"predictMs":99},{"w":2},{"w":3}],"markerSmooth":[150,null,0],"markerPredictMs":[99,null,0]}"#,
        )
        .unwrap();
        broken.sanitize();
        assert_eq!(broken.pen[0].smooth, Some(SMOOTH_MAX));
        assert_eq!(broken.pen[0].predict_ms, Some(PREDICT_MAX_MS));
        assert_eq!(broken.marker_smooth, [Some(SMOOTH_MAX), None, Some(0)]);
        assert_eq!(
            broken.marker_predict_ms,
            [Some(PREDICT_MAX_MS), None, Some(0)]
        );
    }

    #[test]
    fn the_slider_is_logarithmic_and_round_trips_to_steps() {
        assert_eq!(slider_position(PEN_RANGE.0, PEN_RANGE), 0.0);
        assert_eq!(slider_position(PEN_RANGE.1, PEN_RANGE), 1.0);
        assert!(
            slider_position(1.0, PEN_RANGE) > 0.3,
            "thin widths get room"
        );
        for w in [0.5, 1.0, 2.5, 6.0, 12.0] {
            assert_eq!(slider_width(slider_position(w, PEN_RANGE), PEN_RANGE), w);
        }
    }
}
