//! Low-level mouse and keyboard hooks for recording, position picking and key capture.
//!
//! Hooks are installed only while a [`Session`] is alive.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::model::{KeyStroke, MouseButton, Point};
use crate::recorder::{RawEvent, RawKind};

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    /// Report input and let it through. `ignore` lists our own hotkeys.
    Record {
        mouse_path: bool,
        ignore: Vec<KeyStroke>,
    },
    /// Swallow left clicks and report where they were. Arrows move the pointer
    /// by single pixels, Enter picks like a click, Shift keeps picking and Esc
    /// ends the session.
    PickPosition,
    /// Swallow the next key combination and report it. Esc cancels.
    CaptureKey,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HookEvent {
    Raw(RawEvent),
    Picked(Point),
    /// Picked with Shift held: the user wants to pick more.
    PickedMore(Point),
    Captured(KeyStroke),
    Cancelled,
}

struct State {
    mode: Mode,
    events: Sender<HookEvent>,
    wake: Arc<dyn Fn() + Send + Sync>,
    started: Instant,
    /// Also report injected input. Only used by tests.
    accept_injected: bool,
    /// Modifier virtual keys currently held.
    held: Vec<u16>,
    /// Keys whose press was swallowed or ignored, so the release is too.
    suppressed: Vec<u16>,
    /// Point of a pick whose release is still to come.
    picked: Option<Point>,
    /// Enter was pressed during position picking.
    entered: Option<Point>,
    captured: Option<KeyStroke>,
    cancelled: bool,
    done: bool,
}

impl State {
    fn emit(&mut self, event: HookEvent) {
        let _ = self.events.send(event);
        (self.wake)();
    }

    fn raw(&mut self, kind: RawKind) {
        let at = self.started.elapsed();
        self.emit(HookEvent::Raw(RawEvent { at, kind }));
    }

    fn stroke(&self, vk: u16, scan: u16, extended: bool) -> KeyStroke {
        let held = |keys: &[u16]| keys.iter().any(|k| self.held.contains(k) && *k != vk);
        KeyStroke {
            vk,
            scan,
            extended,
            ctrl: held(&[VK_LCONTROL, VK_RCONTROL, VK_CONTROL]),
            shift: held(&[VK_LSHIFT, VK_RSHIFT, VK_SHIFT]),
            alt: held(&[VK_LMENU, VK_RMENU, VK_MENU]),
            win: held(&[VK_LWIN, VK_RWIN]),
        }
    }

    /// Returns true to swallow the event.
    fn on_key(&mut self, vk: u16, scan: u16, extended: bool, down: bool) -> bool {
        let stroke = self.stroke(vk, scan, extended);
        if is_modifier(vk) {
            if down {
                if !self.held.contains(&vk) {
                    self.held.push(vk);
                }
            } else {
                self.held.retain(|k| *k != vk);
            }
        }
        match &self.mode {
            Mode::Record { ignore, .. } => {
                let ours = ignore.iter().any(|h| {
                    h.vk == vk
                        && h.ctrl == stroke.ctrl
                        && h.shift == stroke.shift
                        && h.alt == stroke.alt
                        && h.win == stroke.win
                });
                if down && ours {
                    self.suppressed.push(vk);
                } else if self.suppressed.contains(&vk) {
                    if !down {
                        self.suppressed.retain(|k| *k != vk);
                    }
                } else if !own_window_focused() {
                    let key = KeyStroke {
                        vk,
                        scan,
                        extended,
                        ..KeyStroke::default()
                    };
                    self.raw(RawKind::Key { key, down });
                }
                false
            }
            Mode::PickPosition => self.pick_key(vk, stroke.shift, down),
            Mode::CaptureKey => self.capture(stroke, down),
        }
    }

    fn pick_key(&mut self, vk: u16, shift: bool, down: bool) -> bool {
        match vk {
            VK_ESCAPE => {
                if !down && self.cancelled {
                    self.finish(HookEvent::Cancelled);
                }
                self.cancelled = down;
                true
            }
            VK_RETURN => {
                if down {
                    self.entered = Some(crate::win::input::cursor_pos());
                    true
                } else if let Some(point) = self.entered.take() {
                    self.pick(point);
                    true
                } else {
                    // Pressed before picking began.
                    false
                }
            }
            _ => match arrow(vk, shift) {
                Some((dx, dy)) => {
                    if down {
                        let p = crate::win::input::cursor_pos();
                        crate::win::input::move_to(Point {
                            x: p.x + dx,
                            y: p.y + dy,
                        });
                    }
                    true
                }
                None => false,
            },
        }
    }

    fn pick(&mut self, point: Point) {
        let shift = [VK_LSHIFT, VK_RSHIFT, VK_SHIFT]
            .iter()
            .any(|k| self.held.contains(k));
        if shift {
            self.emit(HookEvent::PickedMore(point));
        } else {
            self.finish(HookEvent::Picked(point));
        }
    }

    /// Reports on release, so the release does not leak to another window.
    fn capture(&mut self, stroke: KeyStroke, down: bool) -> bool {
        if self.done {
            return true;
        }
        if down {
            if stroke.vk == VK_ESCAPE && !stroke.ctrl && !stroke.alt && !stroke.shift {
                self.cancelled = true;
            } else if !is_modifier(stroke.vk) {
                self.captured = Some(stroke);
            } else if self.captured.is_none_or(|k| is_modifier(k.vk)) {
                // A lone modifier counts if nothing else follows.
                self.captured = Some(stroke);
            }
            self.suppressed.push(stroke.vk);
            return true;
        }
        // Releases of keys held before the capture started pass through.
        if !self.suppressed.contains(&stroke.vk) {
            return false;
        }
        if self.cancelled {
            self.finish(HookEvent::Cancelled);
        } else if let Some(key) = self.captured
            && key.vk == stroke.vk
        {
            self.finish(HookEvent::Captured(key));
        }
        true
    }

    fn finish(&mut self, event: HookEvent) {
        self.done = true;
        self.emit(event);
    }

    fn on_mouse(&mut self, message: u32, pos: Point, data: i16, over_own: bool) -> bool {
        let button = match message {
            WM_LBUTTONDOWN => Some((MouseButton::Left, true)),
            WM_LBUTTONUP => Some((MouseButton::Left, false)),
            WM_RBUTTONDOWN => Some((MouseButton::Right, true)),
            WM_RBUTTONUP => Some((MouseButton::Right, false)),
            WM_MBUTTONDOWN => Some((MouseButton::Middle, true)),
            WM_MBUTTONUP => Some((MouseButton::Middle, false)),
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                let button = if data == XBUTTON1 as i16 {
                    MouseButton::X1
                } else {
                    MouseButton::X2
                };
                Some((button, message == WM_XBUTTONDOWN))
            }
            _ => None,
        };
        match &self.mode {
            Mode::Record { mouse_path, .. } => {
                let mouse_path = *mouse_path;
                if over_own {
                    return false;
                }
                if let Some((button, down)) = button {
                    self.raw(RawKind::Button { button, down, pos });
                } else if message == WM_MOUSEMOVE && mouse_path {
                    self.raw(RawKind::Move { pos });
                } else if message == WM_MOUSEWHEEL || message == WM_MOUSEHWHEEL {
                    let notches = i32::from(data) / 120;
                    let (vertical, horizontal) = if message == WM_MOUSEWHEEL {
                        (notches, 0)
                    } else {
                        (0, notches)
                    };
                    if notches != 0 {
                        self.raw(RawKind::Scroll {
                            vertical,
                            horizontal,
                        });
                    }
                }
                false
            }
            Mode::PickPosition => match button {
                Some((MouseButton::Left, true)) if !self.done => {
                    self.picked = Some(pos);
                    true
                }
                Some((MouseButton::Left, false)) => match self.picked.take() {
                    Some(picked) => {
                        self.pick(picked);
                        true
                    }
                    None => false,
                },
                _ => false,
            },
            Mode::CaptureKey => false,
        }
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state(f: impl FnOnce(&mut State) -> bool) -> bool {
    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .is_some_and(f)
}

/// Pointer step of an arrow key: one pixel, ten with Shift.
fn arrow(vk: u16, shift: bool) -> Option<(i32, i32)> {
    let step = if shift { 10 } else { 1 };
    match vk {
        VK_LEFT => Some((-step, 0)),
        VK_RIGHT => Some((step, 0)),
        VK_UP => Some((0, -step)),
        VK_DOWN => Some((0, step)),
        _ => None,
    }
}

fn is_modifier(vk: u16) -> bool {
    [
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ]
    .contains(&vk)
}

fn is_own(window: windows_sys::Win32::Foundation::HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        pid == GetCurrentProcessId()
    }
}

fn own_window_focused() -> bool {
    is_own(unsafe { GetForegroundWindow() })
}

fn own_window_at(point: POINT) -> bool {
    is_own(unsafe { WindowFromPoint(point) })
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows passes a valid KBDLLHOOKSTRUCT for HC_ACTION.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let swallow = with_state(|s| {
            if info.flags & LLKHF_INJECTED != 0 && !s.accept_injected {
                return false;
            }
            s.on_key(
                info.vkCode as u16,
                info.scanCode as u16,
                info.flags & LLKHF_EXTENDED != 0,
                down,
            )
        });
        if swallow {
            return 1;
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows passes a valid MSLLHOOKSTRUCT for HC_ACTION.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let message = wparam as u32;
        // WindowFromPoint is only needed for clicks and moves while recording.
        let over_own = own_window_at(info.pt);
        let swallow = with_state(|s| {
            if info.flags & LLMHF_INJECTED != 0 && !s.accept_injected {
                return false;
            }
            let pos = Point {
                x: info.pt.x,
                y: info.pt.y,
            };
            s.on_mouse(message, pos, (info.mouseData >> 16) as i16, over_own)
        });
        if swallow {
            return 1;
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// Installed hooks. Dropping it removes them.
pub struct Session {
    events: Receiver<HookEvent>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Only one session can exist at a time; drop the old one first.
    pub fn start(mode: Mode, wake: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        Self::start_inner(mode, wake, false)
    }

    fn start_inner(
        mode: Mode,
        wake: impl Fn() + Send + Sync + 'static,
        accept_injected: bool,
    ) -> Option<Self> {
        let (sender, receiver) = channel();
        {
            let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
            if state.is_some() {
                return None;
            }
            *state = Some(State {
                mode,
                events: sender,
                wake: Arc::new(wake),
                started: Instant::now(),
                accept_injected,
                held: held_modifiers(),
                suppressed: Vec::new(),
                picked: None,
                entered: None,
                captured: None,
                cancelled: false,
                done: false,
            });
        }
        // Low-level hooks are called through the message loop of the installing thread.
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::spawn(move || unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
            let mut message: MSG = std::mem::zeroed();
            // Creates the message queue before anyone posts WM_QUIT to it.
            PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let ok = !keyboard.is_null() && !mouse.is_null();
            let _ = ready_tx.send(ok.then(|| GetCurrentThreadId()));
            if ok {
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
            }
            if !keyboard.is_null() {
                UnhookWindowsHookEx(keyboard);
            }
            if !mouse.is_null() {
                UnhookWindowsHookEx(mouse);
            }
        });
        match ready_rx.recv().ok().flatten() {
            Some(thread_id) => Some(Self {
                events: receiver,
                thread_id,
                thread: Some(thread),
            }),
            None => {
                let _ = thread.join();
                *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
                None
            }
        }
    }

    pub fn try_recv(&self) -> Option<HookEvent> {
        self.events.try_recv().ok()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn held_modifiers() -> Vec<u16> {
    [
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ]
    .into_iter()
    .filter(|vk| unsafe { GetAsyncKeyState(i32::from(*vk)) } < 0)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn picking() -> (State, Receiver<HookEvent>) {
        let (events, receiver) = channel();
        let state = State {
            mode: Mode::PickPosition,
            events,
            wake: Arc::new(|| {}),
            started: Instant::now(),
            accept_injected: false,
            held: Vec::new(),
            suppressed: Vec::new(),
            picked: None,
            entered: None,
            captured: None,
            cancelled: false,
            done: false,
        };
        (state, receiver)
    }

    fn click(state: &mut State, x: i32) {
        let at = Point { x, y: 0 };
        assert!(state.on_mouse(WM_LBUTTONDOWN, at, 0, false));
        assert!(state.on_mouse(WM_LBUTTONUP, at, 0, false));
    }

    #[test]
    fn shift_click_keeps_picking() {
        let (mut state, events) = picking();
        assert!(!state.on_key(VK_LSHIFT, 0, false, true));
        click(&mut state, 1);
        click(&mut state, 2);
        assert!(!state.on_key(VK_LSHIFT, 0, false, false));
        click(&mut state, 3);
        let got: Vec<_> = events.try_iter().collect();
        assert_eq!(
            got,
            [
                HookEvent::PickedMore(Point { x: 1, y: 0 }),
                HookEvent::PickedMore(Point { x: 2, y: 0 }),
                HookEvent::Picked(Point { x: 3, y: 0 }),
            ]
        );
    }

    #[test]
    fn escape_cancels_and_a_stray_enter_release_passes() {
        let (mut state, events) = picking();
        assert!(!state.on_key(VK_RETURN, 0, false, false));
        assert!(state.on_key(VK_ESCAPE, 0, false, true));
        assert!(state.on_key(VK_ESCAPE, 0, false, false));
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [HookEvent::Cancelled]
        );
        assert_eq!(arrow(VK_LEFT, false), Some((-1, 0)));
        assert_eq!(arrow(VK_DOWN, true), Some((0, 10)));
        assert_eq!(arrow(VK_F24, true), None);
    }

    /// Uses F24, which no real keyboard or application reacts to.
    #[test]
    #[ignore = "needs an interactive desktop"]
    fn hooks_see_and_swallow_injected_keys() {
        let f24 = KeyStroke {
            vk: VK_F24,
            ..KeyStroke::default()
        };
        let mode = Mode::CaptureKey;
        let session = Session::start_inner(mode, || {}, true).expect("hooks install");
        crate::win::input::key(f24, true);
        crate::win::input::key(f24, false);
        let event = session.events.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(event, HookEvent::Captured(k) if k.vk == VK_F24));
        drop(session);
        assert!(Session::start(Mode::PickPosition, || {}).is_some());
    }
}
