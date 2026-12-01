use crate::{Result, profile, stats::*};
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{
        Diagnostics::{Debug::*, ToolHelp::*},
        Memory::*,
        Threading::*,
    },
};
fn os_error(s: &str) -> String {
    format!("{s}: {}", std::io::Error::last_os_error())
}

fn wide_string(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub struct GameSession {
    handle: Handle,
    pub pid: u32,
    pub base: usize,
    creation: u64,
}

impl GameSession {
    pub fn is_alive(&self) -> bool {
        let mut exit_code = 0;
        unsafe { GetExitCodeProcess(self.handle.0, &mut exit_code) != 0 && exit_code == 259 }
    }

    pub fn find() -> Result<Self> {
        unsafe {
            let snap = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0));
            if snap.0 == INVALID_HANDLE_VALUE {
                return Err(os_error("List processes"));
            }
            let mut pe: PROCESSENTRY32W = zeroed();
            pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut found = Vec::new();
            let mut ok = Process32FirstW(snap.0, &mut pe);
            while ok != 0 {
                if wide_string(&pe.szExeFile).eq_ignore_ascii_case("victory.exe") {
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pe.th32ProcessID);
                    if !h.is_null() {
                        let h = Handle(h);
                        let mut path = vec![0u16; 32768];
                        let mut n = path.len() as u32;
                        if QueryFullProcessImageNameW(h.0, 0, path.as_mut_ptr(), &mut n) != 0
                            && profile::matches_host(&String::from_utf16_lossy(&path[..n as usize]))
                        {
                            found.push(pe.th32ProcessID)
                        }
                    }
                }
                ok = Process32NextW(snap.0, &mut pe);
            }
            if found.len() != 1 {
                return Err(format!(
                    "Expected one matching VIctory runner; found {}",
                    found.len()
                ));
            }
            Self::attach(found[0])
        }
    }

    fn attach(pid: u32) -> Result<Self> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            if h.is_null() {
                return Err(os_error("Open game"));
            }
            let handle = Handle(h);
            let snap = Handle(CreateToolhelp32Snapshot(
                TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32,
                pid,
            ));
            if snap.0 == INVALID_HANDLE_VALUE {
                return Err(os_error("List game modules"));
            }
            let mut me: MODULEENTRY32W = zeroed();
            me.dwSize = size_of::<MODULEENTRY32W>() as u32;
            let mut ok = Module32FirstW(snap.0, &mut me);
            let mut base = 0;
            while ok != 0 {
                if wide_string(&me.szModule).eq_ignore_ascii_case(profile::IMAGE_NAME) {
                    if base != 0 {
                        return Err("Ambiguous game image".into());
                    }
                    base = me.modBaseAddr as usize;
                }
                ok = Module32NextW(snap.0, &mut me)
            }
            if base == 0 {
                return Err("Unsupported game image".into());
            }
            let mut times: [FILETIME; 4] = zeroed();
            if GetProcessTimes(
                handle.0,
                &mut times[0],
                &mut times[1],
                &mut times[2],
                &mut times[3],
            ) == 0
            {
                return Err(os_error("Process identity"));
            }
            let creation = ((times[0].dwHighDateTime as u64) << 32) | times[0].dwLowDateTime as u64;
            let game = Self {
                handle,
                pid,
                base,
                creation,
            };
            let dos = game.read(base, 64)?;
            if &dos[..2] != b"MZ" {
                return Err("Invalid image header".into());
            }
            let nt = u32_at(&dos, 60) as usize;
            if nt > 0x1000 {
                return Err("Invalid image header offset".into());
            }
            let pe = game.read(base + nt, 88)?;
            if &pe[..4] != b"PE\0\0"
                || u32_at(&pe, 8) != profile::PE_TIMESTAMP
                || u32_at(&pe, 80) != profile::IMAGE_SIZE
            {
                return Err("Unsupported title build".into());
            }
            Ok(game)
        }
    }

    pub fn read(&self, address: usize, size: usize) -> Result<Vec<u8>> {
        if address == 0 || size > 1048576 {
            return Err("Invalid read bounds".into());
        }
        let mut b = vec![0; size];
        let mut n = 0;
        if unsafe {
            ReadProcessMemory(
                self.handle.0,
                address as *const c_void,
                b.as_mut_ptr() as *mut c_void,
                size,
                &mut n,
            )
        } == 0
            || n != size
        {
            return Err("Game data unavailable; enter gameplay".into());
        }
        Ok(b)
    }

    fn u32(&self, a: usize) -> Result<u32> {
        Ok(u32_at(&self.read(a, 4)?, 0))
    }

    fn ptr(&self, a: usize) -> Result<usize> {
        Ok(u64_at(&self.read(a, 8)?, 0))
    }

    fn component(&self, reg: usize, slot: usize, index: usize, stride: usize) -> Result<usize> {
        let actual = self.ptr(reg + slot * 16 + 8)?;
        if actual != stride {
            return Err("Component layout changed".into());
        }
        Ok(self.ptr(reg + slot * 16)? + index * stride)
    }

    fn index(&self, table: usize, row: usize, cols: usize, slot: usize) -> Result<usize> {
        let b = self.read(table + 2 * (row * cols + slot), 2)?;
        let i = u16::from_le_bytes([b[0], b[1]]) as usize;
        if i == 65535 {
            return Err("Player component unavailable".into());
        }
        Ok(i)
    }

    pub fn stat(&self, address: usize) -> Result<ResourceState> {
        let b = self.read(address, 0x48)?;
        let count = u32_at(&b, 4) as usize;
        let array = u64_at(&b, 8);
        if !(1..=8).contains(&count) || array == 0 {
            return Err("Invalid stat record count".into());
        }
        let raw = self.read(array, count * 68)?;
        let mut records = Vec::new();
        let mut value = 0.0;
        let mut cap = 0.0;
        for i in 0..count {
            let r = record(&raw[i * 68..(i + 1) * 68], array + i * 68)?;
            value += r.value;
            cap += r.cap;
            records.push(r)
        }
        Ok(ResourceState {
            address,
            array,
            value,
            cap,
            cached: f32::from_bits(u32_at(&b, 0x40)),
            records,
        })
    }

    pub fn snapshot(&self) -> Result<PlayerResources> {
        let b = self.base;
        let rows = self.u32(b + 0xabbeec8)? as usize;
        let cols = self.u32(b + 0xabbeecc)? as usize;
        if cols != 77 || rows == 0 || rows > 131072 {
            return Err("Unsupported player registry".into());
        }
        let table = self.ptr(b + 0xabbeed8)?;
        let registry = self.ptr(b + 0xabbeee8)?;
        let raw = self.read(table, rows * cols * 2)?;
        let mut active = Vec::new();
        for row in 0..rows {
            let at = 2 * (row * cols + 51);
            let index = u16::from_le_bytes([raw[at], raw[at + 1]]) as usize;
            if index != 65535 {
                active.push((row, index))
            }
        }
        if active.len() != 1 {
            return Err("Player is not ready".into());
        }
        let (row, index) = active[0];
        let player = self.component(registry, 51, index, 13248)?;
        let owner = self.ptr(player + 8)? & !15;
        let handle = self.u32(owner + 0x9c)?;
        if handle & 0x3e0000 != 0x60000 || (handle & 0x1ffff) as usize != row {
            return Err("Player identity mismatch".into());
        }
        let g = b + 0xabbf3b0 + (((handle >> 17) & 31) as usize) * 0x238;
        let dc = self.u32(g + 0x14)? as usize;
        let ds = self.read(g + 0x4d, 1)?[0] as usize;
        if dc != 61 || ds != 24 {
            return Err("Unsupported health registry".into());
        }
        let di = self.index(self.ptr(g + 0x20)?, row, dc, ds)?;
        let hc = self.component(self.ptr(g + 0x30)?, ds, di, 2224)?;
        let obj = self.ptr(hc + 0x20)?;
        let hp = self.ptr(obj + 0x68)?;
        let stamina_component =
            self.component(registry, 68, self.index(table, row, cols, 68)?, 200)?;
        if self.ptr(stamina_component + 8)? & !15 != owner {
            return Err("Stamina owner mismatch".into());
        }
        let health = self.stat(hp)?;
        let stamina = self.stat(stamina_component + 0x18)?;
        validate_health(&health)?;
        validate_stamina(&stamina)?;
        Ok(PlayerResources {
            owner,
            handle,
            health,
            stamina,
        })
    }

    pub fn refill_resource(&self, resource: ResourceKind) -> Result<bool> {
        let initial = self.snapshot()?;
        if initial.health.value <= 0.0 {
            return Err("Refill stopped: player is not alive".into());
        }
        let first = if resource == ResourceKind::Stamina {
            &initial.stamina
        } else {
            &initial.health
        };
        if !first.needs_refill() {
            return Ok(false);
        }
        let h = unsafe {
            OpenProcess(
                PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                self.pid,
            )
        };
        if h.is_null() {
            return Err(os_error("Open refill handle"));
        }
        let h = Handle(h);
        let mut times: [FILETIME; 4] = unsafe { zeroed() };
        if unsafe {
            GetProcessTimes(
                h.0,
                &mut times[0],
                &mut times[1],
                &mut times[2],
                &mut times[3],
            )
        } == 0
        {
            return Err(os_error("Verify refill process"));
        }
        let created = ((times[0].dwHighDateTime as u64) << 32) | times[0].dwLowDateTime as u64;
        if created != self.creation {
            return Err("Game restarted".into());
        }
        let mut changed = false;
        for (i, old) in first.records.iter().enumerate() {
            let now = self.snapshot()?;
            let s = if resource == ResourceKind::Stamina {
                now.stamina
            } else {
                now.health
            };
            if now.owner != initial.owner
                || now.handle != initial.handle
                || s.address != first.address
                || s.array != first.array
            {
                return Err("Player changed; refill stopped".into());
            }
            let r = s
                .records
                .get(i)
                .ok_or("ResourceState records changed; refill stopped")?;
            if s.records.len() != first.records.len() {
                return Err("ResourceState records changed; refill stopped".into());
            }
            if r.seed != old.seed || r.id != old.id || r.cap != old.cap {
                return Err("ResourceState layout changed; refill stopped".into());
            }
            if r.value >= r.cap {
                continue;
            }
            let address = r.address + 4;
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { zeroed() };
            if unsafe {
                VirtualQueryEx(
                    self.handle.0,
                    address as *const c_void,
                    &mut mbi,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            } == 0
                || mbi.State != MEM_COMMIT
                || mbi.Protect & PAGE_GUARD != 0
                || !matches!(mbi.Protect & 255, PAGE_READWRITE | PAGE_WRITECOPY)
            {
                return Err("ResourceState memory is not writable".into());
            }
            let fresh = record(&self.read(r.address, 68)?, r.address)?;
            if fresh.seed != r.seed || fresh.id != r.id || fresh.cap != r.cap {
                return Err("ResourceState changed before refill".into());
            }
            let value = encode(r.cap, r.seed);
            let mut n = 0;
            if unsafe {
                WriteProcessMemory(
                    h.0,
                    address as *const c_void,
                    &value as *const u32 as *const c_void,
                    4,
                    &mut n,
                )
            } == 0
                || n != 4
            {
                return Err(os_error("Refill write"));
            }
            changed = true;
        }
        // Refresh the aggregate only after reading the authoritative records back.
        // Use their current sum, rather than assuming no damage occurred during the refill.
        let refreshed = self.snapshot()?;
        let current = if resource == ResourceKind::Stamina {
            &refreshed.stamina
        } else {
            &refreshed.health
        };
        if refreshed.owner != initial.owner
            || refreshed.handle != initial.handle
            || !current.same_layout(first)
            || refreshed.health.value <= 0.
        {
            return Err("Player or resource layout changed; display refresh stopped".into());
        }
        if current.cached != current.value {
            let address = current.address + 0x40;
            let mut region: MEMORY_BASIC_INFORMATION = unsafe { zeroed() };
            if unsafe {
                VirtualQueryEx(
                    self.handle.0,
                    address as *const c_void,
                    &mut region,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            } == 0
                || region.State != MEM_COMMIT
                || region.Protect & PAGE_GUARD != 0
                || !matches!(region.Protect & 255, PAGE_READWRITE | PAGE_WRITECOPY)
            {
                return Err("Resource display cache is not writable".into());
            }
            let mut written = 0;
            if unsafe {
                WriteProcessMemory(
                    h.0,
                    address as *const c_void,
                    &current.value as *const f32 as *const c_void,
                    4,
                    &mut written,
                )
            } == 0
                || written != 4
            {
                return Err(os_error("Resource display refresh"));
            }
            changed = true;
        }
        Ok(changed)
    }
}
