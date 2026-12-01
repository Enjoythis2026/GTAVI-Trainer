use gtavi_core::{
    Result,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::*, Memory::*},
        UI::Input::XboxController::*,
    },
    win,
};
use std::{
    ffi::c_void,
    mem::size_of,
    ptr::null,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};
static BLOCKED: AtomicBool = AtomicBool::new(false);
static FOREGROUND: AtomicUsize = AtomicUsize::new(0);
static KEY: AtomicUsize = AtomicUsize::new(0);
static PAD: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
struct Entered;
impl Entered {
    fn new() -> Self {
        ACTIVE.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::AcqRel);
    }
}

unsafe extern "system" fn foreground() -> HWND {
    let _entered = Entered::new();
    if BLOCKED.load(Ordering::Acquire) {
        return std::ptr::null_mut();
    }
    let original: unsafe extern "system" fn() -> HWND =
        unsafe { std::mem::transmute(FOREGROUND.load(Ordering::Acquire)) };
    unsafe { original() }
}

unsafe extern "system" fn key(code: i32) -> i16 {
    let _entered = Entered::new();
    if BLOCKED.load(Ordering::Acquire) {
        return 0;
    }
    let original: unsafe extern "system" fn(i32) -> i16 =
        unsafe { std::mem::transmute(KEY.load(Ordering::Acquire)) };
    unsafe { original(code) }
}

unsafe extern "system" fn pad(index: u32, state: *mut XINPUT_STATE) -> u32 {
    let _entered = Entered::new();
    let original: unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32 =
        unsafe { std::mem::transmute(PAD.load(Ordering::Acquire)) };
    let result = unsafe { original(index, state) };
    if result == 0 && !state.is_null() && BLOCKED.load(Ordering::Acquire) {
        unsafe {
            (*state).Gamepad = std::mem::zeroed();
            (*state).dwPacketNumber = (*state).dwPacketNumber.wrapping_add(1);
        }
    }
    result
}

struct Patch {
    slot: usize,
    original: usize,
    replacement: usize,
}

pub struct InputGate {
    patches: Vec<Patch>,
}

fn replace(slot: usize, expected: usize, replacement: usize) -> Result<()> {
    unsafe {
        let mut protection = 0;
        if VirtualProtect(
            slot as *const c_void,
            size_of::<usize>(),
            PAGE_READWRITE,
            &mut protection,
        ) == 0
        {
            return Err(win::error("Protect input import"));
        }
        let cell = &*(slot as *const AtomicUsize);
        let changed = cell
            .compare_exchange(expected, replacement, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok();
        let mut ignored = 0;
        let restored = VirtualProtect(
            slot as *const c_void,
            size_of::<usize>(),
            protection,
            &mut ignored,
        ) != 0;
        if !changed || !restored {
            return Err("Input import changed or protection restoration failed".into());
        }
    }
    Ok(())
}

impl InputGate {
    pub fn install() -> Result<Self> {
        let base = unsafe { GetModuleHandleW(null()) } as usize;
        let pe = win::read::<u32>(base + 60)? as usize;
        let imports = win::read::<u32>(base + pe + 24 + 120)? as usize;
        let mut result = Self { patches: vec![] };
        if imports == 0 {
            return Ok(result);
        }
        for descriptor in 0..512 {
            let at = base + imports + descriptor * 20;
            let names = win::read::<u32>(at)? as usize;
            let name = win::read::<u32>(at + 12)?;
            let slots = win::read::<u32>(at + 16)? as usize;
            if name == 0 {
                break;
            }
            if names == 0 || slots == 0 {
                continue;
            }
            for index in 0..4096 {
                let entry = win::read::<usize>(base + names + index * 8)?;
                if entry == 0 {
                    break;
                }
                if entry >> 63 != 0 {
                    continue;
                }
                let bytes = win::read::<[u8; 64]>(base + entry + 2)?;
                let end = bytes.iter().position(|b| *b == 0).unwrap_or(64);
                let pair = match &bytes[..end] {
                    b"GetForegroundWindow" => Some((&FOREGROUND, foreground as *const () as usize)),
                    b"GetAsyncKeyState" => Some((&KEY, key as *const () as usize)),
                    b"XInputGetState" => Some((&PAD, pad as *const () as usize)),
                    _ => None,
                };
                if let Some((original, replacement)) = pair {
                    let slot = base + slots + index * 8;
                    let previous = win::read::<usize>(slot)?;
                    original.store(previous, Ordering::Release);
                    result.patches.push(Patch {
                        slot,
                        original: previous,
                        replacement,
                    });
                    if let Err(error) = replace(slot, previous, replacement) {
                        let _ = result.restore();
                        return Err(error);
                    }
                }
            }
        }
        Ok(result)
    }

    pub fn block(value: bool) {
        BLOCKED.store(value, Ordering::Release)
    }

    pub fn restore(&mut self) -> Result<()> {
        Self::block(false);
        let mut failed = false;
        for patch in self.patches.iter().rev() {
            if let Ok(current) = win::read::<usize>(patch.slot) {
                if current == patch.replacement
                    && replace(patch.slot, patch.replacement, patch.original).is_err()
                {
                    failed = true;
                }
            } else {
                failed = true;
            }
        }
        if failed {
            return Err("Input imports could not be restored; retain module".into());
        }
        for _ in 0..100 {
            if ACTIVE.load(Ordering::Acquire) == 0 {
                self.patches.clear();
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Err("Input callback still active".into())
    }
}
