//! Keep incidental mouse motion from undoing keyboard/controller selection.
use egui::{Pos2, Vec2};

#[derive(Default)]
pub struct MouseSelection {
    anchor: Option<Pos2>,
    resume_at: f64,
}

impl MouseSelection {
    pub fn allow_hover(
        &mut self,
        position: Option<Pos2>,
        delta: Vec2,
        navigating: bool,
        now: f64,
    ) -> bool {
        if navigating {
            self.anchor = position;
            self.resume_at = now + 0.75;
            return false;
        }
        if now < self.resume_at || delta == Vec2::ZERO {
            return false;
        }
        if let (Some(anchor), Some(position)) = (self.anchor, position) {
            if anchor.distance(position) < 6. {
                return false;
            }
            self.anchor = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_selection_survives_pointer_jitter_and_mouse_can_retake_control() {
        let mut mouse = MouseSelection::default();
        let position = Pos2::new(50., 50.);
        assert!(!mouse.allow_hover(Some(position), Vec2::ZERO, true, 1.));
        assert!(!mouse.allow_hover(
            Some(position + Vec2::splat(20.)),
            Vec2::splat(20.),
            false,
            1.1
        ));
        assert!(!mouse.allow_hover(Some(position + Vec2::splat(1.)), Vec2::splat(1.), false, 2.));
        assert!(mouse.allow_hover(
            Some(position + Vec2::splat(10.)),
            Vec2::splat(9.),
            false,
            2.1
        ));
    }
}
