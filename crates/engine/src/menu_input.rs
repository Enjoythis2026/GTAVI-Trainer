//! Capture short presses independently of GPU presentation.
use gtavi_core::{
    Result,
    Win32::UI::{
        Input::{KeyboardAndMouse::*, XboxController::*},
        WindowsAndMessaging::*,
    },
    model::ShortcutLatch,
};
use gtavi_overlay::Navigation;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const MAX_PENDING: usize = 64;

pub enum InputEvent {
    ToggleMenu,
    Navigate(Navigation),
}

#[derive(Default)]
struct NavigationRepeat {
    previous: u16,
    next_repeat: Option<Instant>,
}

impl NavigationRepeat {
    fn sample_at(&mut self, buttons: u16, taps: u16, now: Instant) -> (Navigation, bool) {
        let direction = buttons & 15;
        let changed_direction = direction != self.previous & 15;
        let repeat = direction != 0 && self.next_repeat.is_some_and(|time| now >= time);
        let pressed = (buttons & !self.previous) | taps;
        let emitted = pressed | if repeat { direction } else { 0 };
        if changed_direction {
            self.next_repeat = (direction != 0).then_some(now + Duration::from_millis(220));
        } else if repeat {
            self.next_repeat = Some(now + Duration::from_millis(50));
        }
        self.previous = buttons;
        (
            Navigation {
                vertical: i32::from(emitted & 2 != 0) - i32::from(emitted & 1 != 0),
                horizontal: i32::from(emitted & 8 != 0) - i32::from(emitted & 4 != 0),
                select: emitted & 16 != 0,
                back: emitted & 32 != 0,
                add_quick: emitted & 64 != 0,
                remove_quick: emitted & 128 != 0,
                controller: false,
            },
            pressed == 0 && repeat,
        )
    }

    fn reset(&mut self, buttons: u16) {
        self.previous = buttons;
        self.next_repeat = None;
    }
}

#[derive(Default)]
struct InputBuffer {
    shortcuts: ShortcutLatch,
    navigation: NavigationRepeat,
    pending: VecDeque<InputEvent>,
    suppress_navigation: bool,
}

struct Sample {
    focused: bool,
    visible: bool,
    buttons: u16,
    taps: u16,
    insert: bool,
    insert_tap: bool,
    chord: bool,
    controller: bool,
}

impl InputBuffer {
    fn sample(&mut self, sample: Sample, now: Instant) {
        let toggle = self
            .shortcuts
            .update(sample.focused, sample.insert, sample.chord)
            || (sample.focused && sample.insert_tap);
        if !sample.focused {
            self.pending.clear();
            self.navigation.reset(sample.buttons);
            return;
        }
        if toggle {
            self.pending.clear();
            self.pending.push_back(InputEvent::ToggleMenu);
            self.suppress_navigation = true;
        }
        if sample.buttons == 0 {
            self.suppress_navigation = false;
        }
        if !sample.visible || sample.chord || self.suppress_navigation {
            self.navigation.reset(sample.buttons);
            return;
        }
        let (mut nav, repeat_only) = self.navigation.sample_at(sample.buttons, sample.taps, now);
        nav.controller = sample.controller;
        let active = nav.vertical != 0
            || nav.horizontal != 0
            || nav.select
            || nav.back
            || nav.add_quick
            || nav.remove_quick;
        // Preserve distinct taps, but never build a backlog of held-button repeats.
        if active && self.pending.len() < MAX_PENDING && (!repeat_only || self.pending.is_empty()) {
            self.pending.push_back(InputEvent::Navigate(nav));
        }
    }
}

pub struct InputCapture {
    buffer: Arc<Mutex<InputBuffer>>,
    visible: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl InputCapture {
    pub fn start(game: usize, menu: usize) -> Result<Self> {
        let buffer = Arc::new(Mutex::new(InputBuffer::default()));
        let visible = Arc::new(AtomicBool::new(false));
        let stopping = Arc::new(AtomicBool::new(false));
        let input = Arc::clone(&buffer);
        let shown = Arc::clone(&visible);
        let stop = Arc::clone(&stopping);
        let worker = thread::Builder::new()
            .name("trainer-input".into())
            .spawn(move || {
                let mut controller = None;
                let mut next_discovery = Instant::now();
                while !stop.load(Ordering::Acquire) {
                    let now = Instant::now();
                    let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
                    let mut pad_buttons = 0;
                    if let Some(index) = controller {
                        if unsafe { XInputGetState(index, &mut state) } == 0 {
                            pad_buttons = state.Gamepad.wButtons;
                        } else {
                            controller = None;
                            next_discovery = now;
                        }
                    }
                    if controller.is_none() && now >= next_discovery {
                        for index in 0..4 {
                            if unsafe { XInputGetState(index, &mut state) } == 0 {
                                controller = Some(index);
                                pad_buttons = state.Gamepad.wButtons;
                                break;
                            }
                        }
                        next_discovery = now + Duration::from_secs(1);
                    }
                    let chord_mask = XINPUT_GAMEPAD_LEFT_SHOULDER
                        | XINPUT_GAMEPAD_RIGHT_SHOULDER
                        | XINPUT_GAMEPAD_DPAD_DOWN;
                    let chord = pad_buttons & chord_mask == chord_mask;
                    let mut buttons = 0;
                    let mut taps = 0;
                    for (key, pad, mask) in [
                        (VK_UP, XINPUT_GAMEPAD_DPAD_UP, 1),
                        (VK_DOWN, XINPUT_GAMEPAD_DPAD_DOWN, 2),
                        (VK_LEFT, XINPUT_GAMEPAD_DPAD_LEFT, 4),
                        (VK_RIGHT, XINPUT_GAMEPAD_DPAD_RIGHT, 8),
                        (VK_RETURN, XINPUT_GAMEPAD_A, 16),
                        (VK_ESCAPE, XINPUT_GAMEPAD_B, 32),
                        (0x58, XINPUT_GAMEPAD_X, 64),
                        (0x59, XINPUT_GAMEPAD_Y, 128),
                    ] {
                        let key_state = unsafe { GetAsyncKeyState(key as i32) } as u16;
                        if key_state & 0x8000 != 0 || pad_buttons & pad != 0 {
                            buttons |= mask;
                        }
                        if key_state & 0x8001 == 1 {
                            taps |= mask;
                        }
                    }
                    let insert = unsafe { GetAsyncKeyState(VK_INSERT as i32) } as u16;
                    let foreground = unsafe { GetForegroundWindow() } as usize;
                    let sample = Sample {
                        focused: foreground == game || foreground == menu,
                        visible: shown.load(Ordering::Acquire),
                        buttons,
                        taps,
                        insert: insert & 0x8000 != 0,
                        insert_tap: insert & 0x8001 == 1,
                        chord,
                        controller: pad_buttons != 0,
                    };
                    input
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .sample(sample, now);
                    thread::sleep(Duration::from_millis(4));
                }
            })
            .map_err(|error| format!("Start menu input capture: {error}"))?;
        Ok(Self {
            buffer,
            visible,
            stopping,
            worker: Some(worker),
        })
    }

    pub fn next(&self) -> Option<InputEvent> {
        self.buffer
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .pending
            .pop_front()
    }

    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::Release);
        if !visible {
            self.buffer
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .pending
                .clear();
        }
    }
}

impl Drop for InputCapture {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(buttons: u16) -> Sample {
        Sample {
            focused: true,
            visible: true,
            buttons,
            taps: 0,
            insert: false,
            insert_tap: false,
            chord: false,
            controller: true,
        }
    }

    #[test]
    fn two_taps_survive_a_stalled_render_without_becoming_a_hold() {
        let mut input = InputBuffer::default();
        let start = Instant::now();
        for (ms, buttons) in [(0, 16), (12, 0), (40, 16), (52, 0)] {
            input.sample(sample(buttons), start + Duration::from_millis(ms));
        }
        assert_eq!(input.pending.len(), 2);
        for event in input.pending {
            assert!(matches!(event, InputEvent::Navigate(nav) if nav.select));
        }
    }

    #[test]
    fn directions_repeat_without_backlogging_or_repeating_actions() {
        let mut input = InputBuffer::default();
        let start = Instant::now();
        input.sample(sample(2), start);
        assert!(
            matches!(input.pending.pop_front(), Some(InputEvent::Navigate(nav)) if nav.vertical == 1)
        );
        input.sample(sample(2), start + Duration::from_millis(219));
        assert!(input.pending.is_empty());
        input.sample(sample(2), start + Duration::from_millis(220));
        input.sample(sample(2), start + Duration::from_millis(270));
        assert_eq!(input.pending.len(), 1);
        input.pending.clear();
        input.sample(sample(16), start + Duration::from_millis(280));
        input.sample(sample(16), start + Duration::from_secs(2));
        assert_eq!(input.pending.len(), 1);
    }

    #[test]
    fn focus_loss_discards_pending_actions_and_held_buttons_do_not_retrigger() {
        let mut input = InputBuffer::default();
        let start = Instant::now();
        input.sample(sample(16), start);
        let mut away = sample(16);
        away.focused = false;
        input.sample(away, start);
        input.sample(sample(16), start);
        assert!(input.pending.is_empty());
        input.sample(sample(0), start);
        input.sample(sample(16), start);
        assert_eq!(input.pending.len(), 1);
    }

    #[test]
    fn opening_chord_does_not_move_selection_when_shoulders_release_first() {
        let mut input = InputBuffer::default();
        let start = Instant::now();
        let mut chord = sample(2);
        chord.chord = true;
        input.sample(chord, start);
        assert!(matches!(
            input.pending.pop_front(),
            Some(InputEvent::ToggleMenu)
        ));
        input.sample(sample(2), start);
        assert!(input.pending.is_empty());
        input.sample(sample(0), start);
        input.sample(sample(2), start);
        assert!(
            matches!(input.pending.pop_front(), Some(InputEvent::Navigate(nav)) if nav.vertical == 1)
        );
    }
}
