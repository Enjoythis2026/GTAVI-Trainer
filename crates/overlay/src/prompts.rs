//! Controller glyphs are drawn as shapes, so they do not depend on font symbols.
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};

pub fn button(painter: &Painter, center: Pos2, letter: &str) {
    painter.circle_filled(center, 10., Color32::from_rgb(236, 236, 241));
    painter.circle_stroke(center, 10., Stroke::new(1., Color32::from_rgb(16, 17, 25)));
    painter.text(
        center,
        Align2::CENTER_CENTER,
        letter,
        FontId::proportional(14.),
        Color32::from_rgb(24, 25, 36),
    );
}

pub fn labeled_button(painter: &Painter, origin: Pos2, letter: &str, label: &str, color: Color32) {
    button(painter, origin + Vec2::new(10., 0.), letter);
    painter.text(
        origin + Vec2::new(28., 0.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.),
        color,
    );
}

pub fn navigation(painter: &Painter, origin: Pos2, color: Color32) {
    let center = origin + Vec2::new(10., 0.);
    painter.rect_filled(Rect::from_center_size(center, Vec2::new(7., 21.)), 1, color);
    painter.rect_filled(Rect::from_center_size(center, Vec2::new(21., 7.)), 1, color);
    painter.circle_filled(center, 2., Color32::from_rgb(27, 29, 43));
    painter.text(
        origin + Vec2::new(28., 0.),
        Align2::LEFT_CENTER,
        "Move / adjust",
        FontId::proportional(13.),
        color,
    );
    labeled_button(painter, origin + Vec2::new(156., 0.), "A", "Select", color);
    labeled_button(painter, origin + Vec2::new(250., 0.), "B", "Back", color);
}

pub fn toggle(painter: &Painter, rect: Rect, checked: bool, enabled: bool) {
    let track = Rect::from_center_size(rect.center(), Vec2::new(32., 15.));
    let tint = if checked {
        Color32::from_rgb(239, 139, 183)
    } else {
        Color32::from_rgb(108, 105, 124)
    };
    let tint = if enabled {
        tint
    } else {
        tint.gamma_multiply(0.5)
    };
    painter.rect_filled(track, 8, tint);
    painter.rect_stroke(
        track,
        8,
        Stroke::new(1., Color32::from_white_alpha(90)),
        egui::StrokeKind::Inside,
    );
    let x = if checked {
        track.right() - 8.
    } else {
        track.left() + 8.
    };
    painter.circle_filled(
        Pos2::new(x, track.center().y),
        5.5,
        if enabled {
            Color32::WHITE
        } else {
            Color32::from_gray(155)
        },
    );
}
