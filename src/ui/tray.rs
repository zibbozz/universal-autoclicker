//! Notification area icon and its menu.

use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::icon::{self, Mark, Style};
use crate::win::system;

/// Everything the icon and menu show. The menu is rebuilt only when this changes.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub german: bool,
    pub mark: Mark,
    pub light_taskbar: bool,
    pub tooltip: String,
    pub clicker_running: bool,
    pub macro_running: bool,
    pub recording: bool,
    pub paused: bool,
    pub pausable: bool,
    pub pause_key: String,
    /// Id, name and hotkey label.
    pub macros: Vec<(u64, String, String)>,
    pub profiles: Vec<String>,
    pub active_profile: usize,
    pub toggle_key: String,
    pub record_key: String,
    pub stop_key: String,
}

const MAX_MACROS: usize = 15;

pub struct Tray {
    icon: TrayIcon,
    shown: Option<State>,
}

fn image(mark: Mark, light_taskbar: bool) -> Option<Icon> {
    let style = if light_taskbar {
        Style::TrayOnLight
    } else {
        Style::TrayOnDark
    };
    Icon::from_rgba(icon::render(32, style, mark), 32, 32).ok()
}

impl Tray {
    /// Must be created on the thread that runs the window event loop.
    pub fn new() -> Option<Self> {
        let icon = TrayIconBuilder::new()
            .with_icon(image(Mark::None, false)?)
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        Some(Self { icon, shown: None })
    }

    /// Returns false if Windows did not take the notification.
    pub fn notify(&self, title: &str, text: &str) -> bool {
        system::notify(self.icon.window_handle() as isize, title, text)
    }

    pub fn update(&mut self, state: State) {
        if self.shown.as_ref() == Some(&state) {
            return;
        }
        let _ = self.icon.set_icon(image(state.mark, state.light_taskbar));
        let _ = self.icon.set_tooltip(Some(&state.tooltip));
        if let Ok(menu) = menu(&state) {
            self.icon.set_menu(Some(Box::new(menu)));
        }
        self.shown = Some(state);
    }
}

fn menu(s: &State) -> tray_icon::menu::Result<Menu> {
    let t = |de: &'static str, en: &'static str| if s.german { de } else { en };
    let with_key = |text: &str, key: &str| {
        if key.is_empty() {
            text.to_owned()
        } else {
            format!("{text}\t{key}")
        }
    };
    let item = |id: &str, text: String, enabled: bool| MenuItem::with_id(id, text, enabled, None);
    let busy = s.clicker_running || s.macro_running || s.recording;

    let menu = Menu::new();
    menu.append(&item(
        "open",
        t("Fenster öffnen", "Open window").into(),
        true,
    ))?;
    menu.append(&PredefinedMenuItem::separator())?;

    let clicker = if s.clicker_running {
        t("Klicker stoppen", "Stop clicker")
    } else {
        t("Klicker starten", "Start clicker")
    };
    menu.append(&item(
        "clicker",
        with_key(clicker, &s.toggle_key),
        s.clicker_running || !busy,
    ))?;
    if s.pausable {
        let pause = if s.paused {
            t("Fortsetzen", "Resume")
        } else {
            t("Pausieren", "Pause")
        };
        menu.append(&item("pause", with_key(pause, &s.pause_key), true))?;
    }
    if s.macro_running {
        menu.append(&item("stop", t("Makro stoppen", "Stop macro").into(), true))?;
    }
    let record = if s.recording {
        t("Aufnahme beenden", "Finish recording")
    } else {
        t("Aufnahme starten", "Start recording")
    };
    menu.append(&item(
        "record",
        with_key(record, &s.record_key),
        s.recording || !busy,
    ))?;

    let macros = Submenu::new(t("Makro starten", "Run macro"), !busy);
    if s.macros.is_empty() {
        macros.append(&item(
            "none",
            t("Keine Makros vorhanden", "No macros").into(),
            false,
        ))?;
    }
    for (id, name, key) in s.macros.iter().take(MAX_MACROS) {
        // "&" would mark a mnemonic.
        let name = name.replace('&', "&&");
        macros.append(&item(&format!("macro:{id}"), with_key(&name, key), true))?;
    }
    if s.macros.len() > MAX_MACROS {
        macros.append(&item(
            "macros",
            t("Alle Makros anzeigen", "Show all macros").into(),
            true,
        ))?;
    }
    menu.append(&macros)?;

    let profiles = Submenu::new(t("Profil", "Profile"), !busy);
    for (index, name) in s.profiles.iter().enumerate() {
        profiles.append(&CheckMenuItem::with_id(
            format!("profile:{index}"),
            name.replace('&', "&&"),
            true,
            index == s.active_profile,
            None,
        ))?;
    }
    menu.append(&profiles)?;

    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&item(
        "stop",
        with_key(t("Alles stoppen", "Stop everything"), &s.stop_key),
        true,
    ))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&item(
        "settings",
        t("Einstellungen", "Settings").into(),
        true,
    ))?;
    menu.append(&item("quit", t("Beenden", "Quit").into(), true))?;
    Ok(menu)
}
