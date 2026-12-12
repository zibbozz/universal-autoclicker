//! Small queries about the desktop, and the single instance guard.

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, POINT, RECT, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcessId, INFINITE, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW,
};
use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices};
use windows_sys::Win32::UI::Shell::{
    NIF_INFO, NIIF_USER, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::model::{KeyStroke, Point};

/// winit asks for raw keyboard input. Windows then skips the low-level keyboard
/// hook of this process while one of its own windows has the focus, so key
/// fields would never hear anything. Nothing here reads raw input.
pub fn release_raw_keyboard() {
    let keyboard = RAWINPUTDEVICE {
        // Generic desktop page, keyboard.
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: RIDEV_REMOVE,
        hwndTarget: std::ptr::null_mut(),
    };
    unsafe {
        RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Held by the first instance for as long as it lives.
pub struct Instance {
    show: HANDLE,
}

impl Instance {
    /// `None` if another instance runs; that one is asked to show its window.
    pub fn acquire() -> Option<Self> {
        unsafe {
            let mutex = CreateMutexW(
                std::ptr::null(),
                0,
                wide("Local\\universal-autoclicker").as_ptr(),
            );
            let exists = GetLastError() == ERROR_ALREADY_EXISTS;
            let show = CreateEventW(
                std::ptr::null(),
                0,
                0,
                wide("Local\\universal-autoclicker-show").as_ptr(),
            );
            if exists {
                SetEvent(show);
                return None;
            }
            // The mutex is released by the OS when the process ends.
            let _ = mutex;
            Some(Self { show })
        }
    }

    /// Calls `f` whenever a second instance was started.
    pub fn on_second_start(&self, f: impl Fn() + Send + 'static) {
        let show = self.show as usize;
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(show as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                f();
            }
        });
    }
}

/// True if our window is in the foreground and the pointer is inside it.
/// Sends no window messages, so it is safe to call from the worker thread.
pub fn cursor_over_own_window() -> bool {
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid != GetCurrentProcessId() {
            return false;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut p = POINT { x: 0, y: 0 };
        GetWindowRect(window, &mut rect) != 0
            && GetCursorPos(&mut p) != 0
            && p.x >= rect.left
            && p.x < rect.right
            && p.y >= rect.top
            && p.y < rect.bottom
    }
}

/// True if the point lies within the bounding box of all monitors.
pub fn on_screen(p: Point) -> bool {
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    p.x >= x && p.y >= y && p.x < x + w && p.y < y + h
}

/// The Windows "animation effects" setting.
pub fn animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        );
    }
    enabled != 0
}

/// The taskbar has its own theme, independent of the app theme.
pub fn taskbar_is_light() -> bool {
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
            wide("SystemUsesLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    status == 0 && value == 1
}

/// Shows a Windows notification on the notification area icon owned by `window`.
pub fn notify(window: isize, title: &str, text: &str) -> bool {
    fn fill(out: &mut [u16], value: &str) {
        let max = out.len() - 1;
        for (slot, unit) in out[..max].iter_mut().zip(value.encode_utf16()) {
            *slot = unit;
        }
    }
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window as HWND;
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_USER;
    fill(&mut data.szInfoTitle, title);
    fill(&mut data.szInfo, text);
    // The tray library does not reveal its icon id. Its hidden window owns
    // exactly one icon, so only the right id is accepted.
    (1..=16).any(|id| {
        data.uID = id;
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
    })
}

/// The layout-dependent key name Windows reports, e.g. for umlaut keys.
pub fn key_name(key: KeyStroke) -> Option<String> {
    let (scan, extended) = if key.scan != 0 {
        (u32::from(key.scan), key.extended)
    } else {
        let code = unsafe { MapVirtualKeyW(u32::from(key.vk), MAPVK_VK_TO_VSC_EX) };
        (code & 0xFF, code >> 8 != 0)
    };
    if scan == 0 {
        return None;
    }
    let lparam = ((scan << 16) | (u32::from(extended) << 24)) as i32;
    let mut buffer = [0u16; 32];
    let length = unsafe { GetKeyNameTextW(lparam, buffer.as_mut_ptr(), buffer.len() as i32) };
    (length > 0).then(|| String::from_utf16_lossy(&buffer[..length as usize]))
}
