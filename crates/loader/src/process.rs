use gtavi_core::{
    Result,
    Win32::{
        Foundation::*,
        System::{
            Diagnostics::{Debug::*, ToolHelp::*},
            LibraryLoader::*,
            Memory::*,
            Threading::*,
        },
    },
    win::{self, Handle},
};
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    path::Path,
    ptr::{null, null_mut},
};

fn target_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("victory") && name.ends_with(".exe")
}

pub fn validate_target(pid: u32) -> Result<()> {
    let path = win::process_path(pid)?;
    let name = Path::new(&path)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Target name is unavailable")?;
    if !target_name(name) {
        return Err("Target is not a Victory game process".into());
    }
    Ok(())
}

pub fn targets() -> Result<Vec<(u32, String)>> {
    unsafe {
        let snapshot = Handle::checked(
            CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0),
            "Process snapshot",
        )?;
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut results = Vec::new();
        let mut next = Process32FirstW(snapshot.0, &mut entry);
        while next != 0 {
            let name = win::utf16(&entry.szExeFile);
            if target_name(&name) && !win::find_window(entry.th32ProcessID).is_null() {
                results.push((entry.th32ProcessID, name));
            }
            next = Process32NextW(snapshot.0, &mut entry);
        }
        Ok(results)
    }
}

fn remote_load_library(pid: u32) -> Result<usize> {
    unsafe {
        let kernel = GetModuleHandleW(win::wide("kernel32.dll").as_ptr());
        let function = GetProcAddress(kernel, c"LoadLibraryW".as_ptr().cast())
            .ok_or("LoadLibraryW is unavailable")? as *const () as usize;
        let mut information: MEMORY_BASIC_INFORMATION = zeroed();
        if VirtualQuery(
            function as *const c_void,
            &mut information,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        ) == 0
        {
            return Err(win::error("Locate loader module"));
        }
        let owner = information.AllocationBase as usize;
        let local = win::module_list(GetCurrentProcessId())?;
        let name = &local
            .iter()
            .find(|(_, base, _)| *base == owner)
            .ok_or("Loader module not found")?
            .0;
        let remote = win::module_list(pid)?;
        let base = remote
            .iter()
            .find(|(module, _, _)| module.eq_ignore_ascii_case(name))
            .ok_or("Target loader module not found")?
            .1;
        Ok(base + (function - owner))
    }
}

pub fn load_library(pid: u32, path: &Path) -> Result<()> {
    unsafe {
        let process = Handle::checked(
            OpenProcess(
                PROCESS_CREATE_THREAD
                    | PROCESS_QUERY_INFORMATION
                    | PROCESS_VM_OPERATION
                    | PROCESS_VM_WRITE
                    | PROCESS_VM_READ,
                0,
                pid,
            ),
            "Open target",
        )?;
        let start = remote_load_library(pid)?;
        let path = win::wide(&path.to_string_lossy());
        let size = path.len() * size_of::<u16>();
        let allocation = VirtualAllocEx(
            process.0,
            null(),
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if allocation.is_null() {
            return Err(win::error("Allocate DLL path"));
        }
        let mut written = 0;
        if WriteProcessMemory(
            process.0,
            allocation,
            path.as_ptr().cast(),
            size,
            &mut written,
        ) == 0
            || written != size
        {
            VirtualFreeEx(process.0, allocation, 0, MEM_RELEASE);
            return Err(win::error("Write DLL path"));
        }
        let thread = CreateRemoteThread(
            process.0,
            null(),
            0,
            Some(std::mem::transmute::<
                usize,
                unsafe extern "system" fn(*mut c_void) -> u32,
            >(start)),
            allocation,
            0,
            null_mut(),
        );
        if thread.is_null() {
            VirtualFreeEx(process.0, allocation, 0, MEM_RELEASE);
            return Err(win::error("Start module loader"));
        }
        let thread = Handle::checked(thread, "Module loader thread")?;
        if WaitForSingleObject(thread.0, 15000) != WAIT_OBJECT_0 {
            // The remote thread may still read this buffer. Leave it allocated.
            return Err(
                "Module loader timed out; DLL path retained until the process exits".into(),
            );
        }
        VirtualFreeEx(process.0, allocation, 0, MEM_RELEASE);
        let modules = win::module_list(pid)?;
        if !modules
            .iter()
            .any(|(name, _, _)| name.eq_ignore_ascii_case("gtavi-native.dll"))
        {
            return Err("Windows could not load the trainer DLL".into());
        }
        Ok(())
    }
}
