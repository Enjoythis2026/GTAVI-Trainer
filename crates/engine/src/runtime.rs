use crate::{
    abi::{Argument, NativeFrame},
    handler_map::HANDLERS,
};
use gtavi_core::{
    IMAGE_NAME, IMAGE_SIZE, IMAGE_TIMESTAMP, Result, Win32::System::Threading::*, storage, win,
};
use minhook::MinHook;
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ENTERED: AtomicUsize = AtomicUsize::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);
static API: OnceLock<GameApi> = OnceLock::new();
static SERIAL: Mutex<()> = Mutex::new(());
#[derive(Debug)]
pub struct GameApi {
    pub base: usize,
    pub update: usize,
    handlers: HashMap<u64, usize>,
}

impl GameApi {
    pub fn discover() -> Result<Self> {
        let modules = win::module_list(unsafe { GetCurrentProcessId() })?;
        let found: Vec<_> = modules
            .iter()
            .filter(|(name, _, _)| name.eq_ignore_ascii_case(IMAGE_NAME))
            .collect();
        if found.len() != 1 {
            return Err("Supported game image is not loaded".into());
        }
        let base = found[0].1;
        let pe = win::read::<u32>(base + 60)? as usize;
        if pe > 0x1000
            || win::read::<u16>(base)? != 0x5a4d
            || win::read::<u32>(base + pe)? != 0x4550
            || win::read::<u32>(base + pe + 8)? != IMAGE_TIMESTAMP
            || win::read::<u32>(base + pe + 80)? as usize != IMAGE_SIZE
        {
            return Err("Unsupported game build".into());
        }
        let sections = win::read::<u16>(base + pe + 6)? as usize;
        let optional = win::read::<u16>(base + pe + 20)? as usize;
        let mut text = (0, 0);
        for i in 0..sections {
            let at = base + pe + 24 + optional + i * 40;
            let name = win::read::<[u8; 8]>(at)?;
            if name.starts_with(b".text") {
                text = (
                    base + win::read::<u32>(at + 12)? as usize,
                    win::read::<u32>(at + 8)? as usize,
                );
            }
        }
        if text.0 == 0 || text.1 == 0 || text.1 > IMAGE_SIZE {
            return Err("Invalid executable section".into());
        }
        let code = win::read_memory(unsafe { GetCurrentProcess() } as usize, text.0, text.1)?;
        let pattern = [
            0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d,
            0xb1, 0x10, 0x07, 0, 0,
        ];
        let matches: Vec<_> = code
            .windows(pattern.len())
            .enumerate()
            .filter(|(_, v)| *v == pattern)
            .map(|(i, _)| text.0 + i)
            .collect();
        if matches.len() != 1 {
            return Err("Script update signature is not unique".into());
        }
        let mut handlers = HashMap::new();
        for &(hash, rva) in HANDLERS {
            let address = base + rva as usize;
            if address >= text.0 && address + 128 <= text.0 + text.1 {
                let start = address - text.0;
                let literal = hash.to_le_bytes();
                if code[start..start + 128].windows(8).any(|v| v == literal) {
                    handlers.insert(hash, address);
                }
            }
        }
        if handlers.len() < 6000 {
            return Err(format!(
                "Native map validation incomplete: {}",
                handlers.len()
            ));
        }
        Ok(Self {
            base,
            update: matches[0],
            handlers,
        })
    }

    pub fn call<T: Copy + Default>(&self, hash: u64, args: &[Argument]) -> Result<T> {
        let address = *self
            .handlers
            .get(&hash)
            .ok_or_else(|| format!("Native {hash:016X} is unavailable"))?;
        let mut frame = NativeFrame::new(args)?;
        unsafe { frame.invoke(address) }
    }

    pub fn worker<T: Copy>(&self, rva: usize) -> Result<T> {
        if rva >= IMAGE_SIZE {
            return Err("Game worker is outside the supported image".into());
        }
        let address = self.base + rva;
        if std::mem::size_of::<T>() != std::mem::size_of::<usize>() || !win::executable(address) {
            return Err("Invalid game worker".into());
        }
        Ok(unsafe { std::mem::transmute_copy(&address) })
    }
}

unsafe extern "C" fn on_update(collection: *mut c_void) {
    ENTERED.fetch_add(1, Ordering::AcqRel);
    let original = ORIGINAL.load(Ordering::Acquire);
    if original != 0 {
        let run: unsafe extern "C" fn(*mut c_void) = unsafe { std::mem::transmute(original) };
        unsafe { run(collection) }
    }
    if RUNNING.load(Ordering::Acquire)
        && let Ok(_guard) = SERIAL.try_lock()
    {
        let _ = std::panic::catch_unwind(|| {
            if let Some(api) = API.get() {
                crate::features::tick(api)
            }
        });
    }
    ENTERED.fetch_sub(1, Ordering::AcqRel);
}

pub fn start() -> Result<()> {
    let api = GameApi::discover()?;
    let target = api.update;
    storage::log(&format!(
        "Rust native map: {} verified handlers",
        api.handlers.len()
    ));
    API.set(api).map_err(|_| "Runtime already initialized")?;
    let original = unsafe { MinHook::create_hook(target as *mut c_void, on_update as *mut c_void) }
        .map_err(|e| format!("Hook creation: {e:?}"))?;
    ORIGINAL.store(original as usize, Ordering::Release);
    unsafe { MinHook::enable_hook(target as *mut c_void) }
        .map_err(|e| format!("Hook enable: {e:?}"))?;
    RUNNING.store(true, Ordering::Release);
    Ok(())
}

pub fn ready() -> bool {
    RUNNING.load(Ordering::Acquire)
}

pub fn stop() -> Result<()> {
    RUNNING.store(false, Ordering::Release);
    if let Some(api) = API.get() {
        unsafe { MinHook::disable_hook(api.update as *mut c_void) }
            .map_err(|e| format!("Hook disable: {e:?}"))?;
        let mut idle = 0;
        for _ in 0..200 {
            if ENTERED.load(Ordering::Acquire) == 0 {
                idle += 1
            } else {
                idle = 0
            }
            if idle >= 10 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if idle < 10 {
            return Err("Script callbacks still active; module retained".into());
        }
        unsafe { MinHook::remove_hook(api.update as *mut c_void) }
            .map_err(|e| format!("Hook removal: {e:?}"))?;
    }
    Ok(())
}
