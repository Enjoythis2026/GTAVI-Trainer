//! Bounded Windows-message transport and native module lifecycle.
use std::{
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
const MESSAGE: u32 = WM_APP + 40;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn window(pid: u32) -> HWND {
    unsafe {
        let mut current = null_mut();
        loop {
            current = FindWindowExW(
                null_mut(),
                current,
                wide("GTAVI.Trainer.Menu").as_ptr(),
                null(),
            );
            if current.is_null() {
                return current;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(current, &mut owner);
            if owner == pid {
                return current;
            }
        }
    }
}

pub fn command(window: HWND, command: usize, value: isize) -> Result<usize, String> {
    if window.is_null() {
        return Err("Native backend is not connected".into());
    }
    unsafe {
        let mut result = 0;
        if SendMessageTimeoutW(
            window,
            MESSAGE,
            command,
            value,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            250,
            &mut result,
        ) == 0
        {
            return Err("Native backend did not respond".into());
        }
        Ok(result)
    }
}

pub fn status(window: HWND) -> Result<usize, String> {
    let result = command(window, 6, 0)?;
    if result & 0x4000 == 0 {
        return Err("Native backend protocol mismatch".into());
    }
    Ok(result)
}

pub fn attach(pid: u32) -> Result<Child, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Missing executable directory")?;
    let loader = dir.join("gtavi-native-cli.exe");
    if !loader.is_file() || !dir.join("gtavi-native.dll").is_file() {
        return Err("Native trainer files are missing beside the HUD".into());
    }
    let log = std::fs::File::create(dir.join("native-loader.log")).map_err(|e| e.to_string())?;
    let error = log.try_clone().map_err(|e| e.to_string())?;
    Command::new(loader)
        .args(["attach", &pid.to_string()])
        .current_dir(dir)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(error)
        .spawn()
        .map_err(|e| format!("Native backend launch failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        thread,
        time::{Duration, Instant},
    };
    struct Host(Child);
    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    #[test]
    #[ignore = "Launches isolated native test host, never the game"]
    fn backend_lifecycle_and_fail_closed_commands() {
        let bin = std::path::PathBuf::from(
            std::env::var_os("GTAVI_NATIVE_TEST_DIR")
                .expect("Set GTAVI_NATIVE_TEST_DIR to the native test binaries"),
        );
        let mut host = Host(
            Command::new(bin.join("victory-gtavi-test-host.exe"))
                .creation_flags(0x08000000)
                .spawn()
                .unwrap(),
        );
        let pid = host.0.id();
        let loader = bin.join("gtavi-native-cli.exe");
        let run = |verb: &str| {
            Command::new(&loader)
                .args([verb, &pid.to_string()])
                .creation_flags(0x08000000)
                .output()
                .unwrap()
        };
        let start = Instant::now();
        loop {
            let targets = Command::new(&loader)
                .arg("list")
                .creation_flags(0x08000000)
                .output()
                .unwrap();
            if String::from_utf8_lossy(&targets.stdout).contains(&pid.to_string()) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "Test host did not appear"
            );
            thread::sleep(Duration::from_millis(50));
        }
        for _ in 0..2 {
            let result = run("attach");
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let hwnd = window(pid);
            assert!(!hwnd.is_null());
            assert_eq!(
                status(hwnd).unwrap(),
                0x4000,
                "No supported game image: all gameplay features must stay unavailable"
            );
            for command_id in [3, 4, 5, 8, 999] {
                assert_eq!(
                    command(hwnd, command_id, 1).unwrap(),
                    0,
                    "Unsupported target accepted a write"
                );
            }
            assert_eq!(
                command(hwnd, 7, 0).unwrap(),
                0,
                "Invalid HUD binding accepted"
            );
            let result = run("detach");
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(window(pid).is_null());
            assert!(host.0.try_wait().unwrap().is_none(), "Test host crashed");
        }
    }
}
