//! Explicit, same-user trainer attachment and cooperative detachment.
mod process;
use gtavi_core::{
    Result,
    Win32::{Foundation::*, System::Threading::*},
    ipc::Session,
    win::{self, Handle},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn trainer_path() -> Result<PathBuf> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let path = executable
        .parent()
        .ok_or("Loader directory is unavailable")?
        .join("gtavi-native.dll");
    path.canonicalize()
        .map_err(|e| format!("Trainer DLL is missing: {e}"))
}

fn attached(pid: u32) -> Result<bool> {
    Ok(win::module_list(pid)?
        .iter()
        .any(|(name, _, _)| name.eq_ignore_ascii_case("gtavi-native.dll")))
}

fn attach(pid: u32) -> Result<()> {
    process::validate_target(pid)?;
    if attached(pid)? {
        return Err("GTAVI Trainer is already attached".into());
    }
    if win::module_list(pid)?
        .iter()
        .any(|(name, _, _)| name.eq_ignore_ascii_case("foxhound-native.dll"))
    {
        return Err("Close the existing trainer before attaching GTAVI Trainer".into());
    }
    let game = win::find_window(pid);
    if game.is_null() {
        return Err("Target has no visible game window".into());
    }
    let session = Session::create(pid, game as usize)?;
    process::load_library(pid, &trainer_path()?)?;
    let result = unsafe { WaitForSingleObject(session.ready.0, 15000) };
    if result != WAIT_OBJECT_0 {
        return Err("Trainer did not finish startup within 15 seconds".into());
    }
    if session.startup() != 1 {
        return Err(format!(
            "Trainer startup failed with code {}",
            session.startup()
        ));
    }
    println!("Attached GTAVI Trainer to {pid}. Open with Insert or LB + RB + D-pad Down.");
    Ok(())
}

fn detach(pid: u32) -> Result<()> {
    process::validate_target(pid)?;
    if !attached(pid)? {
        return Err("GTAVI Trainer is not attached".into());
    }
    let stop = unsafe {
        Handle::checked(
            OpenEventW(
                EVENT_MODIFY_STATE,
                0,
                win::session_name(pid, "stop").as_ptr(),
            ),
            "Trainer stop event",
        )?
    };
    if unsafe { SetEvent(stop.0) } == 0 {
        return Err(win::error("Request trainer shutdown"));
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    while attached(pid)? {
        if Instant::now() >= deadline {
            return Err("Trainer was retained because cleanup did not finish. Unpause gameplay and check the trainer log.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("Detached GTAVI Trainer from {pid}.");
    Ok(())
}

fn run() -> Result<()> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    match arguments.as_slice() {
        [command] if command == "list" => {
            for (pid, name) in process::targets()? {
                println!("{pid}\t{name}");
            }
            Ok(())
        }
        [command] if command == "--version" => {
            println!("GTAVI Trainer {}", gtavi_core::version());
            Ok(())
        }
        [command, pid] => {
            let pid = pid
                .parse::<u32>()
                .map_err(|_| "PID must be a positive integer")?;
            match command.as_str() {
                "attach" => attach(pid),
                "detach" => detach(pid),
                _ => Err("Use list, attach PID or detach PID".into()),
            }
        }
        _ => Err("Usage: gtavi-native-cli list | attach PID | detach PID".into()),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
