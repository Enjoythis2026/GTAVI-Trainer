//! Hidden Windows host for resource assists and session lifecycle.
//! The native module owns all visible UI and gameplay-thread actions.
use crate::{Result, bridge, session::GameSession, stats::PlayerResources};
use std::{
    cell::RefCell,
    mem::zeroed,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::ValidateRect,
    System::LibraryLoader::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

const WINDOW_CLASS: &str = "GTAVI.Trainer.Controller";
const ASSIST_PROPERTY: &str = "GTAVI.Trainer.AssistState";
const ASSIST_MESSAGE: u32 = WM_APP + 41;
const POLL_INTERVAL: u32 = 200;
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

#[derive(Default)]
struct ResourceAssists {
    health: bool,
    stamina: bool,
}

impl ResourceAssists {
    fn flags(&self, ready: bool) -> usize {
        (if ready { 0x100 } else { 0 }) | self.health as usize | ((self.stamina as usize) << 1)
    }
}

struct NativeLink {
    window: HWND,
    flags: usize,
    attempted_pid: Option<u32>,
    loader: Option<std::process::Child>,
    last_binding: Instant,
}

impl NativeLink {
    fn new() -> Self {
        Self {
            window: null_mut(),
            flags: 0,
            attempted_pid: None,
            loader: None,
            last_binding: Instant::now() - Duration::from_secs(3),
        }
    }

    fn refresh(&mut self, pid: u32, controller: HWND) -> Result<()> {
        if let Some(child) = self.loader.as_mut()
            && let Some(status) = child.try_wait().map_err(|e| e.to_string())?
        {
            self.loader = None;
            if !status.success() {
                return Err("Native loader failed; see native-loader.log".into());
            }
        }
        let found = bridge::window(pid);
        if self.window != found {
            self.window = found;
            self.flags = 0;
            self.last_binding = Instant::now() - Duration::from_secs(3);
        }
        if found.is_null() {
            if self.attempted_pid != Some(pid) {
                self.attempted_pid = Some(pid);
                self.loader = Some(bridge::attach(pid)?);
            }
            return Ok(());
        }
        // Refresh even if Windows recycles the same HWND after a module reload.
        if self.last_binding.elapsed() >= Duration::from_secs(2) {
            if bridge::command(found, 7, controller as isize)? != 1 {
                return Err("Native menu rejected the controller connection".into());
            }
            self.last_binding = Instant::now();
        }
        self.flags = bridge::status(found)?;
        Ok(())
    }
}

struct SessionController {
    window: HWND,
    game_window: HWND,
    game: Option<GameSession>,
    player: Option<PlayerResources>,
    assists: ResourceAssists,
    native: NativeLink,
    last_discovery: Instant,
    last_status: String,
}

impl SessionController {
    fn new(window: HWND) -> Self {
        Self {
            window,
            game_window: null_mut(),
            game: None,
            player: None,
            assists: ResourceAssists::default(),
            native: NativeLink::new(),
            last_discovery: Instant::now() - Duration::from_secs(3),
            last_status: String::new(),
        }
    }

    fn report(&mut self, message: &str) {
        if self.last_status != message {
            eprintln!("GTAVI Trainer: {message}");
            self.last_status = message.to_owned();
        }
    }

    fn invalidate_resources(&mut self, error: &str) {
        self.player = None;
        self.assists = ResourceAssists::default();
        self.report(error);
    }

    fn focused(&self) -> bool {
        let foreground = unsafe { GetForegroundWindow() };
        !foreground.is_null()
            && (foreground == self.game_window || foreground == self.native.window)
    }

    fn publish(&self) {
        unsafe {
            SetPropW(
                self.window,
                wide(ASSIST_PROPERTY).as_ptr(),
                self.assists.flags(self.player.is_some()) as HANDLE,
            );
        }
    }

    fn handle_assist(&mut self, action: usize, sender: HWND) {
        if sender.is_null() || sender != self.native.window || self.player.is_none() {
            return;
        }
        match action {
            1 => self.assists.health = !self.assists.health,
            2 => self.assists.stamina = !self.assists.stamina,
            3 => {
                let result = self
                    .game
                    .as_ref()
                    .ok_or("Game disconnected".to_owned())
                    .and_then(|game| {
                        game.refill_resource(crate::stats::ResourceKind::Health)?;
                        game.refill_resource(crate::stats::ResourceKind::Stamina)?;
                        game.snapshot()
                    });
                match result {
                    Ok(player) => self.player = Some(player),
                    Err(error) => self.invalidate_resources(&error),
                }
            }
            _ => return,
        }
        self.publish();
    }

    fn poll(&mut self) {
        if self.game.as_ref().is_some_and(|game| !game.is_alive()) {
            self.game = None;
            self.game_window = null_mut();
            self.native = NativeLink::new();
            self.invalidate_resources("Game closed; waiting for another session");
        }
        if self.game.is_none() && self.last_discovery.elapsed() >= Duration::from_secs(2) {
            self.last_discovery = Instant::now();
            match GameSession::find() {
                Ok(game) => self.game = Some(game),
                Err(error) => self.invalidate_resources(&error),
            }
        }
        if let Some(game) = self.game.as_ref() {
            let pid = game.pid;
            self.game_window = find_game_window(pid);
            if let Err(error) = self.native.refresh(pid, self.window) {
                self.report(&error);
            }
            let focused = self.focused();
            let result = self.game.as_ref().unwrap();
            let snapshot = (|| {
                if focused && self.assists.health {
                    result.refill_resource(crate::stats::ResourceKind::Health)?;
                }
                if focused && self.assists.stamina {
                    result.refill_resource(crate::stats::ResourceKind::Stamina)?;
                }
                result.snapshot()
            })();
            match snapshot {
                Ok(player) => {
                    self.player = Some(player);
                    self.report("Player resources ready");
                }
                Err(error) => self.invalidate_resources(&error),
            }
        }
        self.publish();
    }
}

thread_local! { static CONTROLLER: RefCell<Option<SessionController>> = const { RefCell::new(None) }; }
unsafe extern "system" fn collect_game_window(window: HWND, context: LPARAM) -> i32 {
    unsafe {
        let request = &mut *(context as *mut (u32, HWND));
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let mut bounds: RECT = zeroed();
        if pid == request.0
            && IsWindowVisible(window) != 0
            && GetWindow(window, GW_OWNER).is_null()
            && GetClientRect(window, &mut bounds) != 0
            && bounds.right > 640
            && bounds.bottom > 360
        {
            request.1 = window;
            return 0;
        }
        1
    }
}

fn find_game_window(pid: u32) -> HWND {
    let mut request = (pid, null_mut());
    unsafe {
        EnumWindows(Some(collect_game_window), &mut request as *mut _ as isize);
    }
    request.1
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    action: WPARAM,
    sender: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER | ASSIST_MESSAGE => {
                CONTROLLER.with(|state| {
                    if let Some(controller) = state.borrow_mut().as_mut() {
                        match message {
                            WM_TIMER => controller.poll(),
                            ASSIST_MESSAGE => controller.handle_assist(action, sender as HWND),
                            _ => {}
                        }
                    }
                });
                0
            }
            WM_PAINT => {
                ValidateRect(window, null());
                0
            }
            WM_CLOSE => {
                DestroyWindow(window);
                0
            }
            WM_DESTROY => {
                RemovePropW(window, wide(ASSIST_PROPERTY).as_ptr());
                KillTimer(window, 1);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(window, message, action, sender),
        }
    }
}

pub fn run() -> Result<()> {
    unsafe {
        if !FindWindowW(wide(WINDOW_CLASS).as_ptr(), null()).is_null() {
            return Err("GTAVI Trainer is already running".into());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let name = wide(WINDOW_CLASS);
        let mut class: WNDCLASSW = zeroed();
        class.hInstance = instance;
        class.lpszClassName = name.as_ptr();
        class.lpfnWndProc = Some(window_proc);
        if RegisterClassW(&class) == 0 {
            return Err("Cannot register controller window".into());
        }
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            name.as_ptr(),
            wide("GTAVI Trainer Controller").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            UnregisterClassW(name.as_ptr(), instance);
            return Err("Cannot create controller window".into());
        }
        CONTROLLER.with(|state| *state.borrow_mut() = Some(SessionController::new(window)));
        SetTimer(window, 1, POLL_INTERVAL, None);
        let mut message: MSG = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        CONTROLLER.with(|state| *state.borrow_mut() = None);
        UnregisterClassW(name.as_ptr(), instance);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_resources_are_not_advertised_as_ready() {
        let assists = ResourceAssists {
            health: true,
            stamina: false,
        };
        assert_eq!(assists.flags(false) & 0x100, 0);
        assert_eq!(assists.flags(true), 0x101);
        assert_eq!(ResourceAssists::default().flags(true), 0x100);
    }
}
