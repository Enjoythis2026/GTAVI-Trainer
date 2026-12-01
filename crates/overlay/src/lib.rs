//! DirectComposition surface and Rust-rendered trainer menu.
mod confirmation;
mod menu;
mod picker;
mod prompts;
mod quick_actions;
mod selection;
mod slider;
mod surface;
mod weather;
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use gtavi_core::{Result, model::ViewState};
pub use menu::{Command, Navigation};
use std::time::Instant;

pub const WIDTH: i32 = 460;
pub const HEIGHT: i32 = 620;

pub struct Overlay {
    surface: surface::Surface,
    context: egui::Context,
    menu: menu::Menu,
    events: Vec<Event>,
    started: Instant,
    pointer: Pos2,
    scale: f32,
    wheel: i32,
}

impl Overlay {
    pub fn new(window: usize, scale: f32) -> Result<Self> {
        let surface = surface::Surface::new(
            window,
            (WIDTH as f32 * scale) as u32,
            (HEIGHT as f32 * scale) as u32,
        )
        .map_err(|e| e.to_string())?;
        let context = egui::Context::default();
        Ok(Self {
            surface,
            context,
            menu: menu::Menu::new(),
            events: vec![],
            started: Instant::now(),
            pointer: Pos2::ZERO,
            scale,
            wheel: 0,
        })
    }

    pub fn cancel_confirmation(&mut self) {
        self.menu.cancel_confirmation();
    }

    pub fn message(&mut self, message: u32, wparam: usize, lparam: isize) {
        use gtavi_core::Win32::UI::WindowsAndMessaging::*;
        match message {
            WM_MOUSEWHEEL => {
                self.wheel -= ((wparam >> 16) as u16 as i16 as i32).signum();
            }
            WM_MOUSEMOVE => {
                self.pointer = Pos2::new(
                    (lparam as u16 as i16) as f32 / self.scale,
                    ((lparam >> 16) as u16 as i16) as f32 / self.scale,
                );
                self.events.push(Event::PointerMoved(self.pointer));
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP => {
                self.events.push(Event::PointerButton {
                    pos: self.pointer,
                    button: if matches!(message, WM_RBUTTONDOWN | WM_RBUTTONUP) {
                        PointerButton::Secondary
                    } else {
                        PointerButton::Primary
                    },
                    pressed: matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN),
                    modifiers: Modifiers::NONE,
                });
            }
            WM_CHAR => {
                if let Some(character) = char::from_u32(wparam as u32)
                    && !character.is_control()
                {
                    self.events.push(Event::Text(character.to_string()));
                }
            }
            WM_KEYDOWN | WM_KEYUP => {
                let key = match wparam {
                    8 => Some(egui::Key::Backspace),
                    46 => Some(egui::Key::Delete),
                    37 => Some(egui::Key::ArrowLeft),
                    39 => Some(egui::Key::ArrowRight),
                    36 => Some(egui::Key::Home),
                    35 => Some(egui::Key::End),
                    13 => Some(egui::Key::Enter),
                    _ => None,
                };
                if let Some(key) = key {
                    self.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed: message == WM_KEYDOWN,
                        repeat: lparam & (1 << 30) != 0,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            _ => {}
        }
    }

    pub fn render(
        &mut self,
        state: &ViewState,
        mut navigation: Navigation,
    ) -> Result<Vec<Command>> {
        navigation.vertical += std::mem::take(&mut self.wheel);
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(WIDTH as f32, HEIGHT as f32),
            )),
            time: Some(self.started.elapsed().as_secs_f64()),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.scale);
        let mut commands = Vec::new();
        let mut navigation = Some(navigation);
        let output = self.context.run_ui(input, |ui| {
            // egui may repeat a layout pass. Consume navigation and commands only once.
            commands.extend(
                self.menu
                    .draw(ui, state, navigation.take().unwrap_or_default()),
            );
        });
        self.surface
            .render(&self.context, output)
            .map_err(|e| e.to_string())?;
        Ok(commands)
    }
}
