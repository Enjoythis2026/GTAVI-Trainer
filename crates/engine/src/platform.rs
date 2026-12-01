//! Window ownership, input routing and the controller message protocol.
use crate::{features, input_gate::InputGate, runtime};
use gtavi_core::{
    ASSIST_PROPERTY, CONTROLLER_CLASS, MENU_CLASS, Result,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::*,
        UI::{
            HiDpi::*,
            Input::{KeyboardAndMouse::*, XboxController::*},
            WindowsAndMessaging::*,
        },
    },
    model::{Action, Assist, ShortcutLatch},
    win,
};
use gtavi_overlay::{Command, Navigation, Overlay};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{
        Mutex,
        atomic::{AtomicI8, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const CONTROL_MESSAGE: u32 = WM_APP + 40;
const RESOURCE_MESSAGE: u32 = WM_APP + 41;
static WINDOW_EVENTS: Mutex<Vec<(u32, usize, isize)>> = Mutex::new(Vec::new());
static VISIBILITY_REQUEST: AtomicI8 = AtomicI8::new(0);
static CONTROLLER: AtomicUsize = AtomicUsize::new(0);

pub struct MenuWindow {
    window: HWND,
    game: HWND,
    overlay: Option<Overlay>,
    visible: bool,
    pub stopping: bool,
    shortcuts: ShortcutLatch,
    navigation: NavigationRepeat,
    module: HMODULE,
    scale: f32,
}

#[derive(Default)]
struct NavigationRepeat {
    previous: u16,
    next_repeat: Option<Instant>,
}

impl NavigationRepeat {
    fn sample(&mut self, buttons: u16) -> Navigation {
        self.sample_at(buttons, Instant::now())
    }

    fn sample_at(&mut self, buttons: u16, now: Instant) -> Navigation {
        let changed = buttons != self.previous;
        let repeat = self.next_repeat.is_some_and(|deadline| now >= deadline);
        let direction = buttons & 15;
        let emitted = if changed {
            buttons & !self.previous
        } else if repeat {
            direction
        } else {
            0
        };
        if changed {
            self.next_repeat = Some(now + Duration::from_millis(220));
        } else if repeat {
            self.next_repeat = Some(now + Duration::from_millis(50));
        }
        self.previous = buttons;
        Navigation {
            vertical: i32::from(emitted & 2 != 0) - i32::from(emitted & 1 != 0),
            horizontal: i32::from(emitted & 8 != 0) - i32::from(emitted & 4 != 0),
            select: emitted & 16 != 0,
            back: emitted & 32 != 0,
            add_quick: emitted & 64 != 0,
            remove_quick: emitted & 128 != 0,
            controller: false,
        }
    }
}

impl MenuWindow {
    pub fn create(game: HWND, module: HMODULE) -> Result<Box<Self>> {
        let mut result = Box::new(Self {
            window: null_mut(),
            game,
            overlay: None,
            visible: false,
            stopping: false,
            shortcuts: ShortcutLatch::default(),
            navigation: NavigationRepeat::default(),
            module,
            scale: 1.,
        });
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let class = win::wide(MENU_CLASS);
            let definition = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&definition) == 0 {
                return Err(win::error("Register menu class"));
            }
            result.window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                class.as_ptr(),
                win::wide("GTAVI Trainer").as_ptr(),
                WS_POPUP,
                0,
                0,
                gtavi_overlay::WIDTH,
                gtavi_overlay::HEIGHT,
                game,
                null_mut(),
                module,
                (&mut *result as *mut Self).cast(),
            );
            if result.window.is_null() {
                UnregisterClassW(class.as_ptr(), module);
                return Err(win::error("Create menu window"));
            }
            result.scale = GetDpiForWindow(result.window).max(96) as f32 / 96.;
            let width = (gtavi_overlay::WIDTH as f32 * result.scale).round() as i32;
            let height = (gtavi_overlay::HEIGHT as f32 * result.scale).round() as i32;
            SetWindowPos(
                result.window,
                null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            result.overlay = Some(Overlay::new(result.window as usize, result.scale)?);
            apply_glass(result.window, width, height, result.scale);
        }
        Ok(result)
    }

    fn set_visible(&mut self, visible: bool) {
        if self.visible != visible {
            gtavi_core::storage::log(if visible {
                "Menu opened"
            } else {
                "Menu closed"
            });
        }
        self.visible = visible;
        features::MENU_OPEN.store(visible, Ordering::Release);
        InputGate::block(visible);
        unsafe {
            if visible {
                ClipCursor(null());
                self.position();
                ShowWindow(self.window, SW_SHOW);
                SetForegroundWindow(self.window);
                SetFocus(self.window);
            } else {
                if let Some(overlay) = &mut self.overlay {
                    overlay.cancel_confirmation();
                }
                ShowWindow(self.window, SW_HIDE);
                if GetForegroundWindow() == self.window {
                    SetForegroundWindow(self.game);
                }
            }
        }
    }

    unsafe fn position(&self) {
        unsafe {
            let mut origin = POINT { x: 0, y: 0 };
            ClientToScreen(self.game, &mut origin);
            SetWindowPos(
                self.window,
                HWND_TOP,
                origin.x + 24,
                origin.y + 58,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn focused(&self) -> bool {
        let foreground = unsafe { GetForegroundWindow() };
        foreground == self.game || foreground == self.window
    }

    fn controller_bits(&self) -> usize {
        let controller = CONTROLLER.load(Ordering::Acquire) as HWND;
        unsafe {
            if IsWindow(controller) == 0 {
                return 0;
            }
            GetPropW(controller, win::wide(ASSIST_PROPERTY).as_ptr()) as usize
        }
    }

    fn dispatch(&mut self, command: Command) {
        match command {
            Command::Game(action) => {
                if let Err(error) = features::enqueue(action) {
                    features::report(error);
                }
            }
            Command::Resource(id) => {
                if self.controller_bits() & 0x100 == 0 {
                    features::report("Resource controller is not ready");
                } else {
                    if let Err(error) = post_resource_request(
                        CONTROLLER.load(Ordering::Acquire) as HWND,
                        self.window,
                        id,
                    ) {
                        features::report(error);
                    }
                }
            }
            Command::Close => self.set_visible(false),
            Command::Quit => {
                unsafe {
                    PostMessageW(CONTROLLER.load(Ordering::Acquire) as HWND, WM_CLOSE, 0, 0);
                }
                self.stopping = true;
            }
        }
    }

    pub fn frame(&mut self) -> Result<()> {
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            match VISIBILITY_REQUEST.swap(0, Ordering::AcqRel) {
                1 => self.set_visible(true),
                -1 => self.set_visible(false),
                _ => {}
            }
            let events = std::mem::take(
                &mut *WINDOW_EVENTS
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()),
            );
            if let Some(overlay) = &mut self.overlay {
                for (message, wparam, lparam) in events {
                    overlay.message(message, wparam, lparam);
                }
            }
            if IsWindow(self.game) == 0 {
                self.stopping = true;
                return Ok(());
            }
            let mut state: XINPUT_STATE = std::mem::zeroed();
            let mut buttons = 0;
            for index in 0..4 {
                if XInputGetState(index, &mut state) == 0 {
                    buttons = state.Gamepad.wButtons;
                    break;
                }
            }
            let chord = buttons
                & (XINPUT_GAMEPAD_LEFT_SHOULDER
                    | XINPUT_GAMEPAD_RIGHT_SHOULDER
                    | XINPUT_GAMEPAD_DPAD_DOWN)
                == (XINPUT_GAMEPAD_LEFT_SHOULDER
                    | XINPUT_GAMEPAD_RIGHT_SHOULDER
                    | XINPUT_GAMEPAD_DPAD_DOWN);
            let focused = self.focused();
            if self
                .shortcuts
                .update(focused, GetAsyncKeyState(VK_INSERT as i32) != 0, chord)
            {
                self.set_visible(!self.visible);
            }
            if !focused && self.visible {
                self.set_visible(false);
            }
            if !self.visible {
                self.navigation.sample(0);
                return Ok(());
            }
            self.position();
            let mut nav_buttons = 0;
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
                if GetAsyncKeyState(key as i32) != 0 || (!chord && buttons & pad != 0) {
                    nav_buttons |= mask;
                }
            }
            let mut navigation = self.navigation.sample(nav_buttons);
            navigation.controller = buttons != 0;
            let mut view = features::view();
            view.assist_bits = self.controller_bits();
            if let Some(overlay) = &mut self.overlay {
                for command in overlay.render(&view, navigation)? {
                    self.dispatch(command);
                }
            }
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        self.set_visible(false);
    }
}

impl Drop for MenuWindow {
    fn drop(&mut self) {
        self.set_visible(false);
        self.overlay.take();
        unsafe {
            if !self.window.is_null() {
                DestroyWindow(self.window);
            }
            UnregisterClassW(win::wide(MENU_CLASS).as_ptr(), self.module);
        }
    }
}

fn post_resource_request(controller: HWND, sender: HWND, action: usize) -> Result<()> {
    if controller.is_null() || sender.is_null() || !(1..=3).contains(&action) {
        return Err("Resource request has no valid controller or sender".into());
    }
    // The controller accepts requests only from its bound menu window.
    if unsafe { PostMessageW(controller, RESOURCE_MESSAGE, action, sender as isize) } == 0 {
        return Err(format!(
            "Could not send resource request: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

fn protocol_command(id: usize, value: isize) -> isize {
    match id {
        1 => {
            VISIBILITY_REQUEST.store(1, Ordering::Release);
            1
        }
        2 => {
            VISIBILITY_REQUEST.store(-1, Ordering::Release);
            1
        }
        6 => {
            let state = features::view();
            let mut flags = 0x4000;
            if runtime::ready() {
                flags |= 1 | 16 | 32 | 64;
                for (assist, bit) in [
                    (Assist::Nitro, 2),
                    (Assist::Fuel, 4),
                    (Assist::VehicleProtection, 8),
                ] {
                    if state.assists.get(&assist) == Some(&true) {
                        flags |= bit;
                    }
                }
            }
            flags
        }
        7 => {
            let window = value as HWND;
            unsafe {
                if window.is_null() || IsWindow(window) == 0 {
                    return 0;
                }
                let mut class = [0u16; 128];
                if GetClassNameW(window, class.as_mut_ptr(), 128) == 0
                    || win::utf16(&class) != CONTROLLER_CLASS
                {
                    return 0;
                }
            }
            CONTROLLER.store(value as usize, Ordering::Release);
            1
        }
        3 | 4 | 8 => {
            let assist = match id {
                3 => Assist::Nitro,
                4 => Assist::Fuel,
                _ => Assist::VehicleProtection,
            };
            isize::from(features::enqueue(Action::Toggle(assist, value != 0)).is_ok())
        }
        5 => isize::from(features::enqueue(Action::Repair).is_ok()),
        _ => 0,
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == CONTROL_MESSAGE {
        return protocol_command(wparam, lparam);
    }
    if message == WM_CLOSE {
        VISIBILITY_REQUEST.store(-1, Ordering::Release);
        return 0;
    }
    if message == WM_ERASEBKGND {
        return 1;
    }
    if matches!(
        message,
        WM_MOUSEMOVE
            | WM_MOUSEWHEEL
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_RBUTTONDOWN
            | WM_RBUTTONUP
            | WM_CHAR
            | WM_KEYDOWN
            | WM_KEYUP
    ) && let Ok(mut events) = WINDOW_EVENTS.lock()
        && events.len() < 1024
    {
        events.push((message, wparam, lparam));
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
// The blur is confined to the rounded menu window; the game remains sharp.
unsafe fn apply_glass(window: HWND, width: i32, height: i32, scale: f32) {
    #[repr(C)]
    struct Accent {
        state: i32,
        flags: i32,
        color: u32,
        animation: i32,
    }
    #[repr(C)]
    struct CompositionData {
        attribute: i32,
        data: *mut c_void,
        length: usize,
    }
    unsafe {
        let region = CreateRoundRectRgn(
            0,
            0,
            width + 1,
            height + 1,
            (16. * scale) as i32,
            (16. * scale) as i32,
        );
        if SetWindowRgn(window, region, 1) == 0 {
            DeleteObject(region);
        }
        let library = GetModuleHandleW(win::wide("user32.dll").as_ptr());
        if let Some(address) =
            GetProcAddress(library, c"SetWindowCompositionAttribute".as_ptr().cast())
        {
            let apply: unsafe extern "system" fn(HWND, *const CompositionData) -> i32 =
                std::mem::transmute(address);
            let mut accent = Accent {
                state: 4,
                flags: 0,
                color: 0x802b1d1b,
                animation: 0,
            };
            let data = CompositionData {
                attribute: 19,
                data: (&mut accent as *mut Accent).cast(),
                length: std::mem::size_of::<Accent>(),
            };
            apply(window, &data);
        }
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;

    #[test]
    fn directions_repeat_but_actions_require_a_new_press() {
        let start = Instant::now();
        let mut input = NavigationRepeat::default();
        assert_eq!(input.sample_at(2, start).vertical, 1);
        assert_eq!(
            input
                .sample_at(2, start + Duration::from_millis(219))
                .vertical,
            0
        );
        assert_eq!(
            input
                .sample_at(2, start + Duration::from_millis(220))
                .vertical,
            1
        );
        assert_eq!(
            input
                .sample_at(2, start + Duration::from_millis(270))
                .vertical,
            1
        );
        assert!(
            input
                .sample_at(16, start + Duration::from_millis(271))
                .select
        );
        assert!(!input.sample_at(16, start + Duration::from_secs(1)).select);
        input.sample_at(0, start + Duration::from_secs(2));
        assert!(input.sample_at(16, start + Duration::from_secs(3)).select);
    }
    #[test]
    fn resource_request_preserves_the_menu_sender_in_the_windows_message() {
        unsafe {
            let window = CreateWindowExW(
                0,
                win::wide("STATIC").as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!window.is_null());
            let sender = window;
            assert!(post_resource_request(window, null_mut(), 3).is_err());
            post_resource_request(window, sender, 3).unwrap();
            let mut message: MSG = std::mem::zeroed();
            let received = PeekMessageW(
                &mut message,
                window,
                RESOURCE_MESSAGE,
                RESOURCE_MESSAGE,
                PM_REMOVE,
            );
            DestroyWindow(window);
            assert_ne!(received, 0);
            assert_eq!(message.wParam, 3);
            assert_eq!(message.lParam, sender as isize);
        }
    }
}
