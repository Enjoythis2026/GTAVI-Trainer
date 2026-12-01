//! Per-process loader handshake. Handles remain open until startup completes.
use crate::{
    Result,
    Win32::{
        Foundation::*,
        System::{Memory::*, Threading::*},
    },
    win::{self, Handle, SessionHeader},
};
use std::{
    ptr::null,
    sync::atomic::{AtomicI32, Ordering},
};

pub struct Session {
    _mapping: Handle,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    pub ready: Handle,
    pub stop: Handle,
}

impl Session {
    pub fn create(pid: u32, game_window: usize) -> Result<Self> {
        unsafe {
            let mapping = Handle::checked(
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    null(),
                    PAGE_READWRITE,
                    0,
                    std::mem::size_of::<SessionHeader>() as u32,
                    win::session_name(pid, "session").as_ptr(),
                ),
                "Create session",
            )?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return Err("A trainer session already exists".into());
            }
            let ready = Handle::checked(
                CreateEventW(null(), 1, 0, win::session_name(pid, "ready").as_ptr()),
                "Ready event",
            )?;
            let stop = Handle::checked(
                CreateEventW(null(), 1, 0, win::session_name(pid, "stop").as_ptr()),
                "Stop event",
            )?;
            let session = Self::map(mapping, ready, stop)?;
            std::ptr::write(
                session.view.Value.cast::<SessionHeader>(),
                SessionHeader {
                    game_window,
                    startup: 0,
                },
            );
            Ok(session)
        }
    }

    pub fn open(pid: u32) -> Result<Self> {
        unsafe {
            let mapping = Handle::checked(
                OpenFileMappingW(
                    FILE_MAP_ALL_ACCESS,
                    0,
                    win::session_name(pid, "session").as_ptr(),
                ),
                "Open session",
            )?;
            let ready = Handle::checked(
                OpenEventW(
                    EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                    0,
                    win::session_name(pid, "ready").as_ptr(),
                ),
                "Open ready event",
            )?;
            let stop = Handle::checked(
                OpenEventW(
                    EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                    0,
                    win::session_name(pid, "stop").as_ptr(),
                ),
                "Open stop event",
            )?;
            Self::map(mapping, ready, stop)
        }
    }

    fn map(mapping: Handle, ready: Handle, stop: Handle) -> Result<Self> {
        let view = unsafe {
            MapViewOfFile(
                mapping.0,
                FILE_MAP_ALL_ACCESS,
                0,
                0,
                std::mem::size_of::<SessionHeader>(),
            )
        };
        if view.Value.is_null() {
            return Err(win::error("Map session"));
        }
        Ok(Self {
            _mapping: mapping,
            view,
            ready,
            stop,
        })
    }

    pub fn game_window(&self) -> usize {
        unsafe { (*self.view.Value.cast::<SessionHeader>()).game_window }
    }

    fn status(&self) -> &AtomicI32 {
        unsafe {
            AtomicI32::from_ptr(std::ptr::addr_of_mut!(
                (*self.view.Value.cast::<SessionHeader>()).startup
            ))
        }
    }

    pub fn startup(&self) -> i32 {
        self.status().load(Ordering::Acquire)
    }

    pub fn complete(&self, status: i32) {
        self.status().store(status, Ordering::Release);
        unsafe {
            SetEvent(self.ready.0);
        }
    }

    pub fn stopped(&self) -> bool {
        unsafe { WaitForSingleObject(self.stop.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
        }
    }
}
