//! The position picking overlay: a dimmed desktop with markers, a crosshair and
//! a magnifier at the pointer. It only draws; input stays with the hooks. All of
//! its windows let the mouse through, so it can never block the desktop.

use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use windows_sys::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::model::Point;

/// Redraws the markers; posted to the overlay thread.
const UPDATE: u32 = WM_APP + 1;
/// Screen pixels shown by the magnifier, and how much they are enlarged.
const SOURCE: i32 = 21;
const ZOOM: i32 = 8;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}
const ACCENT: COLORREF = rgb(0x5F, 0xD3, 0x8D);
const PANEL: COLORREF = rgb(0x1E, 0x23, 0x28);
const TEXT: COLORREF = rgb(0xED, 0xF0, 0xF2);
const MUTED: COLORREF = rgb(0xA7, 0xB0, 0xB8);
const INK: COLORREF = rgb(0x0E, 0x1A, 0x13);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Overlay {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
    markers: Arc<Mutex<Vec<Point>>>,
}

impl Overlay {
    /// `hints` are the lines below the coordinates.
    pub fn show(markers: Vec<Point>, hints: Vec<String>) -> Option<Self> {
        let markers = Arc::new(Mutex::new(markers));
        let shared = markers.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            let mut message: MSG = std::mem::zeroed();
            // Creates the message queue before anyone posts to it.
            PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let Some(mut view) = View::create(shared, hints) else {
                let _ = ready_tx.send(None);
                return;
            };
            let _ = ready_tx.send(Some(GetCurrentThreadId()));
            view.draw_scrim();
            view.follow();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                match message.message {
                    UPDATE => view.draw_scrim(),
                    WM_TIMER => view.follow(),
                    _ => {
                        DispatchMessageW(&message);
                    }
                }
            }
            view.destroy();
        });
        match ready_rx.recv().ok().flatten() {
            Some(thread_id) => Some(Self {
                thread_id,
                thread: Some(thread),
                markers,
            }),
            None => {
                let _ = thread.join();
                None
            }
        }
    }

    pub fn set_markers(&self, markers: Vec<Point>) {
        *self.markers.lock().unwrap_or_else(|e| e.into_inner()) = markers;
        unsafe {
            PostThreadMessageW(self.thread_id, UPDATE, 0, 0);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The windows, owned by the overlay thread.
struct View {
    scrim: HWND,
    lines: [HWND; 2],
    panel: HWND,
    markers: Arc<Mutex<Vec<Point>>>,
    hints: Vec<Vec<u16>>,
    /// Virtual screen: left, top, width, height.
    desk: (i32, i32, i32, i32),
}

unsafe fn register(name: &[u16], brush: HBRUSH) {
    let class = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: unsafe { GetModuleHandleW(std::ptr::null()) },
        lpszClassName: name.as_ptr(),
        hbrBackground: brush,
        ..unsafe { std::mem::zeroed() }
    };
    // Fails harmlessly when the class already exists.
    unsafe { RegisterClassW(&class) };
}

unsafe fn window(class: &[u16]) -> HWND {
    let style =
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    unsafe {
        let handle = CreateWindowExW(
            style,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        // Keeps the overlay out of the magnifier's screen copy. The variable
        // allows screenshots of the overlay while testing.
        if !handle.is_null() && std::env::var_os("UAC_OVERLAY_CAPTURE").is_none() {
            SetWindowDisplayAffinity(handle, WDA_EXCLUDEFROMCAPTURE);
        }
        handle
    }
}

impl View {
    unsafe fn create(markers: Arc<Mutex<Vec<Point>>>, hints: Vec<String>) -> Option<Self> {
        unsafe {
            let desk = (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            );
            let plain = wide("uac-overlay");
            // The line class keeps its brush for the life of the process.
            let line = wide("uac-overlay-line");
            register(&plain, std::ptr::null_mut());
            register(&line, CreateSolidBrush(ACCENT));
            let view = Self {
                scrim: window(&plain),
                lines: [window(&line), window(&line)],
                panel: window(&plain),
                markers,
                hints: hints.iter().map(|h| h.encode_utf16().collect()).collect(),
                desk,
            };
            let all = [view.scrim, view.lines[0], view.lines[1], view.panel];
            if all.iter().any(|w| w.is_null()) {
                view.destroy();
                return None;
            }
            for w in [view.lines[0], view.lines[1], view.panel] {
                SetLayeredWindowAttributes(w, 0, 255, LWA_ALPHA);
            }
            for w in all {
                ShowWindow(w, SW_SHOWNOACTIVATE);
            }
            SetTimer(view.panel, 1, 16, None);
            Some(view)
        }
    }

    unsafe fn destroy(&self) {
        unsafe {
            for w in [self.panel, self.lines[0], self.lines[1], self.scrim] {
                if !w.is_null() {
                    DestroyWindow(w);
                }
            }
        }
    }

    /// 35 % black over everything, with a numbered dot on each known position.
    unsafe fn draw_scrim(&mut self) {
        let (left, top, width, height) = self.desk;
        let markers = self
            .markers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let memory = CreateCompatibleDC(screen);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                screen,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if !bitmap.is_null() && !bits.is_null() {
                let old = SelectObject(memory, bitmap);
                let count = width as usize * height as usize;
                // SAFETY: the section holds width × height 32-bit pixels.
                let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), count);
                pixels.fill(0x59 << 24);
                let radius = 13;
                let font = font(17, true, "Segoe UI");
                let old_font = SelectObject(memory, font);
                SetBkMode(memory, TRANSPARENT as i32);
                SetTextColor(memory, INK);
                let dot = |p: &Point, pixels: &mut [u32], paint: &dyn Fn(u32) -> u32| {
                    for dy in -radius..=radius {
                        for dx in -radius..=radius {
                            let (x, y) = (p.x - left + dx, p.y - top + dy);
                            if dx * dx + dy * dy <= radius * radius
                                && (0..width).contains(&x)
                                && (0..height).contains(&y)
                            {
                                let i = y as usize * width as usize + x as usize;
                                pixels[i] = paint(pixels[i]);
                            }
                        }
                    }
                };
                for (number, p) in markers.iter().enumerate() {
                    dot(p, pixels, &|_| 0xFF5F_D38D);
                    let text = wide(&(number + 1).to_string());
                    SetTextAlign(memory, TA_CENTER);
                    TextOutW(
                        memory,
                        p.x - left,
                        p.y - top - 9,
                        text.as_ptr(),
                        text.len() as i32 - 1,
                    );
                    GdiFlush();
                    // GDI clears the alpha of the pixels it draws on.
                    dot(p, pixels, &|c| c | 0xFF00_0000);
                }
                let position = POINT { x: left, y: top };
                let size = SIZE {
                    cx: width,
                    cy: height,
                };
                let origin = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                UpdateLayeredWindow(
                    self.scrim, screen, &position, &size, memory, &origin, 0, &blend, ULW_ALPHA,
                );
                SelectObject(memory, old_font);
                DeleteObject(font);
                SelectObject(memory, old);
                DeleteObject(bitmap);
            }
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), screen);
        }
    }

    /// Moves crosshair and magnifier to the pointer.
    unsafe fn follow(&mut self) {
        let (left, top, width, height) = self.desk;
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut p) == 0 {
                return;
            }
            let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
            let (mut dpi, mut unused) = (96u32, 96u32);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
            let px = |v: i32| v * dpi as i32 / 96;
            let thin = px(1).max(1);
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            let none = std::ptr::null_mut();
            SetWindowPos(self.lines[0], none, left, p.y, width, thin, flags);
            SetWindowPos(self.lines[1], none, p.x, top, thin, height, flags);

            let zoomed = SOURCE * px(ZOOM);
            let pad = px(8);
            let line = px(18);
            let panel_width = (zoomed + 2 * pad).max(px(250));
            let panel_height = zoomed + 3 * pad + px(24) + line * self.hints.len() as i32;
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(monitor, &mut info);
            let area = info.rcMonitor;
            // Below right of the pointer, flipped where it would leave the monitor.
            let gap = px(24);
            let x = if p.x + gap + panel_width > area.right {
                p.x - gap - panel_width
            } else {
                p.x + gap
            };
            let y = if p.y + gap + panel_height > area.bottom {
                p.y - gap - panel_height
            } else {
                p.y + gap
            };
            SetWindowPos(self.panel, none, x, y, panel_width, panel_height, flags);

            let screen = GetDC(std::ptr::null_mut());
            let target = GetDC(self.panel);
            let memory = CreateCompatibleDC(target);
            let bitmap = CreateCompatibleBitmap(target, panel_width, panel_height);
            let old = SelectObject(memory, bitmap);
            fill(memory, 0, 0, panel_width, panel_height, PANEL);

            let zoom_left = (panel_width - zoomed) / 2;
            SetStretchBltMode(memory, COLORONCOLOR);
            StretchBlt(
                memory,
                zoom_left,
                pad,
                zoomed,
                zoomed,
                screen,
                p.x - SOURCE / 2,
                p.y - SOURCE / 2,
                SOURCE,
                SOURCE,
                SRCCOPY,
            );
            // Frame around the pixel that a click would hit.
            let cell = px(ZOOM);
            let at = SOURCE / 2 * cell;
            let pixel = RECT {
                left: zoom_left + at - 1,
                top: pad + at - 1,
                right: zoom_left + at + cell + 1,
                bottom: pad + at + cell + 1,
            };
            let accent = CreateSolidBrush(ACCENT);
            FrameRect(memory, &pixel, accent);
            DeleteObject(accent);

            SetBkMode(memory, TRANSPARENT as i32);
            SetTextAlign(memory, TA_LEFT);
            let mono = font(px(18), true, "Consolas");
            let sans = font(px(14), false, "Segoe UI");
            let old_font = SelectObject(memory, mono);
            SetTextColor(memory, TEXT);
            let coords = wide(&format!("X {}   Y {}", p.x, p.y));
            let mut y_text = zoomed + 2 * pad;
            TextOutW(
                memory,
                pad,
                y_text,
                coords.as_ptr(),
                coords.len() as i32 - 1,
            );
            y_text += px(24);
            SelectObject(memory, sans);
            SetTextColor(memory, MUTED);
            for hint in &self.hints {
                TextOutW(memory, pad, y_text, hint.as_ptr(), hint.len() as i32);
                y_text += line;
            }
            BitBlt(
                target,
                0,
                0,
                panel_width,
                panel_height,
                memory,
                0,
                0,
                SRCCOPY,
            );

            SelectObject(memory, old_font);
            SelectObject(memory, old);
            DeleteObject(mono);
            DeleteObject(sans);
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(self.panel, target);
            ReleaseDC(std::ptr::null_mut(), screen);
            ValidateRect(self.panel, std::ptr::null());
        }
    }
}

unsafe fn fill(dc: HDC, x: i32, y: i32, width: i32, height: i32, color: COLORREF) {
    let rect = RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    };
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &rect, brush);
        DeleteObject(brush);
    }
}

unsafe fn font(height: i32, bold: bool, face: &str) -> HFONT {
    let weight = if bold { FW_SEMIBOLD } else { FW_NORMAL };
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            wide(face).as_ptr(),
        )
    }
}
