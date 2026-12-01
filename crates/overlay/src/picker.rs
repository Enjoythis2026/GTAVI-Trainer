//! A bounded dropdown list with mouse and controller navigation.
use crate::menu::Navigation;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy)]
pub enum Kind {
    VehicleCategory,
    VehicleModel,
    WeaponCategory,
    WeaponModel,
}
pub struct Picker {
    pub kind: Kind,
    pub selected: usize,
    pub choices: Vec<String>,
    pub anchor: Option<Rect>,
}
pub enum Outcome {
    Open,
    Cancel,
    Select(usize),
}
impl Picker {
    pub fn draw(&mut self, ui: &mut egui::Ui, nav: Navigation) -> Outcome {
        if nav.back {
            return Outcome::Cancel;
        }
        if self.choices.is_empty() {
            return Outcome::Cancel;
        }
        self.selected = (self.selected as i32 + nav.vertical + nav.horizontal * 7)
            .rem_euclid(self.choices.len() as i32) as usize;
        if nav.select {
            return Outcome::Select(self.selected);
        }
        let panel = ui.max_rect();
        ui.painter()
            .rect_filled(panel.shrink(1.), 8, Color32::from_black_alpha(100));
        let height = 36. * self.choices.len().min(7) as f32 + 62.;
        let preferred_y = self
            .anchor
            .map_or(panel.top() + 120., |row| row.bottom() + 2.);
        let top = preferred_y.min(panel.bottom() - height - 16.);
        let rect = Rect::from_min_size(
            Pos2::new(panel.left() + 18., top),
            Vec2::new(panel.width() - 36., height),
        );
        ui.painter().rect(
            rect,
            6,
            Color32::from_rgb(31, 33, 47),
            Stroke::new(1., Color32::from_gray(160)),
            StrokeKind::Inside,
        );
        let start = self.selected.saturating_sub(6);
        for (index, label) in self.choices.iter().enumerate().skip(start).take(7) {
            let row = Rect::from_min_size(
                rect.min + Vec2::new(6., 6. + (index - start) as f32 * 36.),
                Vec2::new(rect.width() - 12., 35.),
            );
            let selected = index == self.selected;
            if selected {
                ui.painter()
                    .rect_filled(row, 0, Color32::from_rgb(226, 225, 231));
            }
            let color = if selected {
                Color32::from_rgb(31, 32, 44)
            } else {
                Color32::from_gray(236)
            };
            ui.painter().with_clip_rect(row.shrink(4.)).text(
                row.left_center() + Vec2::new(8., 0.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                color,
            );
            if ui
                .interact(row, ui.id().with(index), Sense::click())
                .clicked()
            {
                return Outcome::Select(index);
            }
        }
        crate::prompts::labeled_button(
            ui.painter(),
            rect.left_bottom() + Vec2::new(12., -30.),
            "A",
            "Choose",
            Color32::WHITE,
        );
        let cancel = Rect::from_min_size(
            rect.left_bottom() + Vec2::new(150., -47.),
            Vec2::new(90., 32.),
        );
        crate::prompts::labeled_button(
            ui.painter(),
            cancel.left_center(),
            "B",
            "Cancel",
            Color32::WHITE,
        );
        if ui
            .interact(cancel, ui.id().with("cancel"), Sense::click())
            .clicked()
        {
            return Outcome::Cancel;
        }
        ui.painter().text(
            rect.right_bottom() - Vec2::new(12., 28.),
            Align2::RIGHT_CENTER,
            format!("{} / {}", self.selected + 1, self.choices.len()),
            FontId::proportional(12.),
            Color32::from_gray(180),
        );
        Outcome::Open
    }
}
