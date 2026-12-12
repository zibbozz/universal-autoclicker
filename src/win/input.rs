//! Synthetic mouse and keyboard input via `SendInput`.

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos, XBUTTON1, XBUTTON2};

use crate::model::{KeyStroke, MouseButton, Point};

const WHEEL_NOTCH: i32 = 120;

fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        // Fails silently when the foreground window is elevated and we are not (UIPI).
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            );
        }
    }
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn keyboard_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn cursor_pos() -> Point {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut p);
    }
    Point { x: p.x, y: p.y }
}

/// Moves the cursor to virtual-desktop coordinates (may be negative on multi-monitor setups).
pub fn move_to(p: Point) {
    unsafe {
        SetCursorPos(p.x, p.y);
    }
    // A zero relative move makes applications that only watch input events notice the jump.
    send(&[mouse_input(MOUSEEVENTF_MOVE, 0)]);
}

pub fn mouse_button(button: MouseButton, down: bool) {
    let (down_flag, up_flag, data) = match button {
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        MouseButton::X1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1 as i32),
        MouseButton::X2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2 as i32),
    };
    send(&[mouse_input(if down { down_flag } else { up_flag }, data)]);
}

pub fn scroll(vertical: i32, horizontal: i32) {
    if vertical != 0 {
        send(&[mouse_input(
            MOUSEEVENTF_WHEEL,
            vertical.saturating_mul(WHEEL_NOTCH),
        )]);
    }
    if horizontal != 0 {
        send(&[mouse_input(
            MOUSEEVENTF_HWHEEL,
            horizontal.saturating_mul(WHEEL_NOTCH),
        )]);
    }
}

/// Presses or releases the key itself, without its modifiers.
pub fn key(key: KeyStroke, down: bool) {
    let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
    if key.extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = if key.scan != 0 {
        key.scan
    } else {
        unsafe { MapVirtualKeyW(u32::from(key.vk), MAPVK_VK_TO_VSC) as u16 }
    };
    // Scan codes are what games read; fall back to the virtual key if there is none.
    let input = if scan != 0 {
        keyboard_input(0, scan, flags | KEYEVENTF_SCANCODE)
    } else {
        keyboard_input(key.vk, 0, flags)
    };
    send(&[input]);
}

/// The modifier keys of a stroke, in press order.
pub fn modifiers(stroke: KeyStroke) -> Vec<KeyStroke> {
    [
        (stroke.ctrl, VK_LCONTROL, false),
        (stroke.shift, VK_LSHIFT, false),
        (stroke.alt, VK_LMENU, false),
        (stroke.win, VK_LWIN, true),
    ]
    .into_iter()
    .filter(|(held, ..)| *held)
    .map(|(_, vk, extended)| KeyStroke {
        vk,
        extended,
        ..KeyStroke::default()
    })
    .collect()
}

pub fn text(text: &str) {
    for unit in text.replace("\r\n", "\n").encode_utf16() {
        match unit {
            0x0A => send(&[
                keyboard_input(VK_RETURN, 0, 0),
                keyboard_input(VK_RETURN, 0, KEYEVENTF_KEYUP),
            ]),
            0x09 => send(&[
                keyboard_input(VK_TAB, 0, 0),
                keyboard_input(VK_TAB, 0, KEYEVENTF_KEYUP),
            ]),
            _ => send(&[
                keyboard_input(0, unit, KEYEVENTF_UNICODE),
                keyboard_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            ]),
        }
    }
}

/// True while the key is held.
pub fn is_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

/// True while any modifier key is physically held.
pub fn any_modifier_down() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
}
