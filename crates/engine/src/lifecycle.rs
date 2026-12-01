//! DLL startup and cooperative shutdown, outside the Windows loader lock.
use crate::{features, input_gate::InputGate, platform::MenuWindow, runtime};
use gtavi_core::{
    Result,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    ipc::Session,
    model::Action,
    storage,
};
use std::{
    ffi::c_void,
    ptr::null,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

fn run(module: HMODULE) -> Result<()> {
    let session = Session::open(unsafe { GetCurrentProcessId() })?;
    let game = session.game_window() as HWND;
    let mut owner = 0;
    unsafe {
        GetWindowThreadProcessId(game, &mut owner);
    }
    if game.is_null() || owner != unsafe { GetCurrentProcessId() } {
        session.complete(2);
        return Err("Session window does not belong to this process".into());
    }
    let mut menu = match MenuWindow::create(game, module) {
        Ok(menu) => menu,
        Err(error) => {
            session.complete(3);
            return Err(error);
        }
    };
    // An unsupported host may display diagnostics, but cannot execute game actions.
    if let Err(error) = runtime::start() {
        storage::log(&error);
        features::report(error);
    }
    let mut gate = match InputGate::install() {
        Ok(gate) => gate,
        Err(error) => {
            session.complete(4);
            return Err(error);
        }
    };
    session.complete(1);
    while !session.stopped() && !menu.stopping {
        if let Err(error) = menu.frame() {
            storage::log(&error);
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    menu.hide();
    if runtime::ready() {
        features::enqueue(Action::Shutdown)?;
        let mut next_notice = Instant::now() + Duration::from_secs(12);
        while !features::CLEANUP_DONE.load(Ordering::Acquire) {
            if Instant::now() >= next_notice {
                storage::log("Waiting for gameplay to resume so overrides can be restored");
                next_notice = Instant::now() + Duration::from_secs(30);
            }
            menu.frame()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        runtime::stop()?;
    }
    gate.restore()?;
    drop(menu);
    drop(session);
    Ok(())
}

unsafe extern "system" fn worker(parameter: *mut c_void) -> u32 {
    let module = parameter as HMODULE;
    let outcome = std::panic::catch_unwind(|| run(module));
    match outcome {
        Ok(Ok(())) => unsafe { FreeLibraryAndExitThread(module, 0) },
        Ok(Err(error)) => storage::log(&format!("Trainer retained: {error}")),
        Err(_) => storage::log("Trainer worker panicked; module retained for callback safety"),
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 {
        unsafe {
            DisableThreadLibraryCalls(module);
            let thread = CreateThread(
                null(),
                0,
                Some(worker),
                module.cast(),
                0,
                std::ptr::null_mut(),
            );
            if thread.is_null() {
                return 0;
            }
            CloseHandle(thread);
        }
    }
    1
}
