//! Confirmation state never dispatches an action merely by opening the prompt.
use crate::{
    menu::{Command, Navigation},
    quick_actions::Target,
};
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Vec2};
use gtavi_core::model::Action;

pub enum Pending {
    Execute(Command),
    RemoveShortcut(Target),
    DeleteLocation(String),
}
pub struct Confirmation {
    pub title: String,
    pub detail: String,
    pub confirm_label: &'static str,
    pub pending: Pending,
    accept_selected: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Waiting,
    Cancel,
    Accept,
}
impl Confirmation {
    pub fn new(
        title: impl Into<String>,
        detail: impl Into<String>,
        label: &'static str,
        pending: Pending,
    ) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            confirm_label: label,
            pending,
            accept_selected: false,
        }
    }
    pub fn for_teleport(command: &Command) -> Option<Self> {
        let detail = match command {
            Command::Game(Action::Waypoint) => {
                "Travel to your current waypoint? The destination will use the higher terrain or water surface."
                    .to_owned()
            }
            Command::Game(Action::Teleport(place)) => {
                format!(
                    "Travel to {}?\nX {:.1}   Y {:.1}   Z {:.1}",
                    place.name,
                    place.position.x,
                    place.position.y,
                    place.position.z,
                )
            }
            _ => return None,
        };
        Some(Self::new(
            "CONFIRM TELEPORT",
            detail,
            "Teleport",
            Pending::Execute(command.clone()),
        ))
    }
    pub fn navigate(&mut self, nav: Navigation) -> Decision {
        if nav.back {
            return Decision::Cancel;
        }
        if nav.horizontal != 0 || nav.vertical != 0 {
            self.accept_selected = !self.accept_selected;
        }
        if nav.select {
            if self.accept_selected {
                Decision::Accept
            } else {
                Decision::Cancel
            }
        } else {
            Decision::Waiting
        }
    }
    pub fn draw(&mut self, ui: &mut egui::Ui, nav: Navigation) -> Decision {
        let mut decision = self.navigate(nav);
        let panel = ui.max_rect().shrink(1.);
        ui.painter()
            .rect_filled(panel, 8, Color32::from_black_alpha(160));
        let dialog = Rect::from_center_size(panel.center(), Vec2::new(panel.width() - 40., 280.));
        ui.painter().rect(
            dialog,
            8,
            Color32::from_rgb(32, 34, 49),
            Stroke::new(1., Color32::from_gray(165)),
            StrokeKind::Inside,
        );
        ui.painter().text(
            dialog.left_top() + Vec2::new(18., 20.),
            Align2::LEFT_TOP,
            &self.title,
            FontId::proportional(19.),
            Color32::WHITE,
        );
        let text = ui.painter().layout(
            self.detail.clone(),
            FontId::proportional(15.),
            Color32::from_gray(210),
            dialog.width() - 36.,
        );
        ui.painter().galley(
            dialog.left_top() + Vec2::new(18., 58.),
            text,
            Color32::WHITE,
        );
        let width = (dialog.width() - 48.) / 2.;
        for (index, label, accept) in [(0, "Cancel", false), (1, self.confirm_label, true)] {
            let rect = Rect::from_min_size(
                dialog.left_bottom() + Vec2::new(18. + index as f32 * (width + 12.), -56.),
                Vec2::new(width, 36.),
            );
            let selected = self.accept_selected == accept;
            ui.painter().rect_filled(
                rect,
                3,
                if selected {
                    Color32::from_rgb(235, 234, 240)
                } else {
                    Color32::from_rgb(56, 58, 74)
                },
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(16.),
                if selected {
                    Color32::from_rgb(28, 29, 40)
                } else {
                    Color32::WHITE
                },
            );
            if ui
                .interact(rect, ui.id().with(("confirm", index)), Sense::click())
                .clicked()
            {
                decision = if accept {
                    Decision::Accept
                } else {
                    Decision::Cancel
                };
            }
        }
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn teleport_requires_an_explicit_confirmation_and_defaults_to_cancel() {
        let mut prompt = Confirmation::for_teleport(&Command::Game(Action::Waypoint)).unwrap();
        assert_eq!(
            prompt.navigate(Navigation::default()) as u8,
            Decision::Waiting as u8
        );
        assert_eq!(
            prompt.navigate(Navigation {
                select: true,
                ..Default::default()
            }) as u8,
            Decision::Cancel as u8
        );
        let mut prompt = Confirmation::for_teleport(&Command::Game(Action::Waypoint)).unwrap();
        prompt.navigate(Navigation {
            horizontal: 1,
            ..Default::default()
        });
        assert_eq!(
            prompt.navigate(Navigation {
                select: true,
                ..Default::default()
            }) as u8,
            Decision::Accept as u8
        );
        assert!(Confirmation::for_teleport(&Command::Game(Action::Repair)).is_none());
    }
}
