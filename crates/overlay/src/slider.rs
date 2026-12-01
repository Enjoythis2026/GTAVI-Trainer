//! Thin, outlined HUD sliders with discrete values and a generous mouse target.
use egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy)]
pub struct Range {
    pub minimum: f32,
    pub maximum: f32,
    pub step: f32,
}

impl Range {
    pub fn fraction(self, value: f32) -> f32 {
        ((value - self.minimum) / (self.maximum - self.minimum)).clamp(0., 1.)
    }

    pub fn value_at(self, fraction: f32) -> f32 {
        let value = self.minimum + fraction.clamp(0., 1.) * (self.maximum - self.minimum);
        (self.minimum + ((value - self.minimum) / self.step).round() * self.step)
            .clamp(self.minimum, self.maximum)
    }
}

pub fn track(row: Rect) -> Rect {
    Rect::from_center_size(
        row.right_center() - Vec2::new(126., 0.),
        Vec2::new(104., 7.),
    )
}

pub fn draw(painter: &Painter, track: Rect, fraction: f32, selected: bool, enabled: bool) {
    let opacity = if enabled { 1. } else { 0.4 };
    let outline = Color32::from_rgb(41, 33, 48).gamma_multiply(opacity);
    let fill = Color32::from_rgb(247, 130, 180).gamma_multiply(opacity);
    let background = if selected {
        Color32::from_rgb(179, 168, 190)
    } else {
        Color32::from_rgb(123, 109, 140)
    }
    .gamma_multiply(opacity);
    let x = track.left() + fraction.clamp(0., 1.) * track.width();
    painter.rect_filled(track, 0, background);
    painter.rect_filled(
        Rect::from_min_max(track.min, Pos2::new(x, track.bottom())),
        0,
        fill,
    );
    painter.rect_stroke(track, 0, Stroke::new(1., outline), StrokeKind::Inside);
    let thumb = Rect::from_center_size(Pos2::new(x, track.center().y), Vec2::new(3., 12.));
    painter.rect_filled(thumb, 0, fill);
    painter.rect_stroke(thumb, 0, Stroke::new(1., outline), StrokeKind::Outside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_clamps_to_endpoints_and_snaps_to_steps() {
        let range = Range {
            minimum: 0.1,
            maximum: 1.,
            step: 0.05,
        };
        assert_eq!(range.value_at(-1.), 0.1);
        assert_eq!(range.value_at(2.), 1.);
        assert!((range.value_at(0.51) - 0.55).abs() < 0.0001);
        assert_eq!(range.fraction(1.), 1.);
        let cash = Range {
            minimum: 0.,
            maximum: 10_000_000.,
            step: 1000.,
        };
        assert_eq!(cash.value_at(0.12345), 1_235_000.);
    }
}
