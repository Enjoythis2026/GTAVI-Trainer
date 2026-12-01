use crate::{Result, Win32};
use Win32::{
    Foundation::*,
    System::{
        Diagnostics::{Debug::*, ToolHelp::*},
        Memory::*,
        Threading::*,
    },
    UI::WindowsAndMessaging::*,
};
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::null_mut,
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn error(label: &str) -> String {
    format!("{label}: {}", std::io::Error::last_os_error())
}

pub struct Handle(pub HANDLE);
impl Handle {
    pub fn checked(handle: HANDLE, label: &str) -> Result<Self> {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            Err(error(label))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                CloseHandle(self.0);
            }
        }
    }
}

pub fn utf16(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
}

pub fn module_list(pid: u32) -> Result<Vec<(String, usize, String)>> {
    unsafe {
        // The loader can change the module list while Toolhelp is copying it.
        let mut snapshot = INVALID_HANDLE_VALUE;
        for _ in 0..20 {
            snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if snapshot != INVALID_HANDLE_VALUE || GetLastError() != ERROR_BAD_LENGTH {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let snap = Handle::checked(snapshot, "Module snapshot")?;
        let mut entry: MODULEENTRY32W = zeroed();
        entry.dwSize = size_of::<MODULEENTRY32W>() as u32;
        let mut result = vec![];
        let mut next = Module32FirstW(snap.0, &mut entry);
        while next != 0 {
            result.push((
                utf16(&entry.szModule),
                entry.modBaseAddr as usize,
                utf16(&entry.szExePath),
            ));
            next = Module32NextW(snap.0, &mut entry);
        }
        Ok(result)
    }
}

pub fn read_memory(process: usize, address: usize, length: usize) -> Result<Vec<u8>> {
    if address == 0 || length > 0x10000000 {
        return Err("Invalid memory read".into());
    }
    let mut bytes = vec![0; length];
    let mut read = 0;
    unsafe {
        if ReadProcessMemory(
            process as HANDLE,
            address as *const c_void,
            bytes.as_mut_ptr().cast(),
            length,
            &mut read,
        ) == 0
            || read != length
        {
            return Err(error("Memory read"));
        }
    }
    Ok(bytes)
}

pub fn read<T: Copy>(address: usize) -> Result<T> {
    let bytes = read_memory(
        unsafe { GetCurrentProcess() } as usize,
        address,
        size_of::<T>(),
    )?;
    Ok(unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast()) })
}

pub fn write<T: Copy>(address: usize, value: &T) -> Result<()> {
    unsafe {
        let mut region: MEMORY_BASIC_INFORMATION = zeroed();
        if VirtualQuery(
            address as *const c_void,
            &mut region,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        ) == 0
            || region.State != MEM_COMMIT
            || region.Protect & PAGE_GUARD != 0
            || !matches!(region.Protect & 255, PAGE_READWRITE | PAGE_WRITECOPY)
        {
            return Err("Target is not writable data".into());
        }
        let mut count = 0;
        if WriteProcessMemory(
            GetCurrentProcess(),
            address as *mut c_void,
            (value as *const T).cast(),
            size_of::<T>(),
            &mut count,
        ) == 0
            || count != size_of::<T>()
        {
            return Err(error("Memory write"));
        }
    }
    Ok(())
}

pub fn executable(address: usize) -> bool {
    unsafe {
        let mut r: MEMORY_BASIC_INFORMATION = zeroed();
        VirtualQuery(
            address as *const c_void,
            &mut r,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        ) != 0
            && r.State == MEM_COMMIT
            && r.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
            && r.Protect
                & (PAGE_EXECUTE
                    | PAGE_EXECUTE_READ
                    | PAGE_EXECUTE_READWRITE
                    | PAGE_EXECUTE_WRITECOPY)
                != 0
    }
}

pub fn process_path(pid: u32) -> Result<String> {
    unsafe {
        let handle = Handle::checked(
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid),
            "Process",
        )?;
        let mut path = vec![0u16; 32768];
        let mut length = path.len() as u32;
        if QueryFullProcessImageNameW(handle.0, 0, path.as_mut_ptr(), &mut length) == 0 {
            return Err(error("Process path"));
        }
        Ok(String::from_utf16_lossy(&path[..length as usize]))
    }
}

pub fn session_name(pid: u32, suffix: &str) -> Vec<u16> {
    wide(&format!("Local\\gtavi-native.v1.{pid}.{suffix}"))
}

#[repr(C)]
pub struct SessionHeader {
    pub game_window: usize,
    pub startup: i32,
}

pub fn find_window(pid: u32) -> HWND {
    unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> i32 {
        unsafe {
            let r = &mut *(param as *mut (u32, HWND, i64));
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == r.0 && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
                let mut rect: RECT = zeroed();
                GetClientRect(hwnd, &mut rect);
                let area = (rect.right as i64) * (rect.bottom as i64);
                if area > r.2 {
                    r.1 = hwnd;
                    r.2 = area;
                }
            }
            1
        }
    }
    let mut found: (u32, HWND, i64) = (pid, null_mut(), 0);
    unsafe {
        EnumWindows(Some(visit), &mut found as *mut _ as isize);
    }
    found.1
}
