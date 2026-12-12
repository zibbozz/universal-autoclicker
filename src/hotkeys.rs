//! Key names, the hotkey string format, validation and global registration.

use std::collections::HashMap;

use global_hotkey::GlobalHotKeyManager;
use global_hotkey::hotkey::HotKey;

use crate::model::{KeyStroke, Settings, Target};
use crate::win::system;

/// Virtual key, `global_hotkey` code name, German label, English label.
const NAMED: &[(u16, &str, &str, &str)] = &[
    (0x08, "Backspace", "Rücktaste", "Backspace"),
    (0x09, "Tab", "Tab", "Tab"),
    (0x0D, "Enter", "Eingabe", "Enter"),
    (0x13, "Pause", "Pause", "Pause"),
    (0x14, "CapsLock", "Feststell", "Caps Lock"),
    (0x1B, "Escape", "Esc", "Esc"),
    (0x20, "Space", "Leertaste", "Space"),
    (0x21, "PageUp", "Bild auf", "PgUp"),
    (0x22, "PageDown", "Bild ab", "PgDn"),
    (0x23, "End", "Ende", "End"),
    (0x24, "Home", "Pos1", "Home"),
    (0x25, "ArrowLeft", "Links", "Left"),
    (0x26, "ArrowUp", "Hoch", "Up"),
    (0x27, "ArrowRight", "Rechts", "Right"),
    (0x28, "ArrowDown", "Runter", "Down"),
    (0x2C, "PrintScreen", "Druck", "PrtSc"),
    (0x2D, "Insert", "Einfg", "Ins"),
    (0x2E, "Delete", "Entf", "Del"),
    (0x6A, "NumpadMultiply", "Num *", "Num *"),
    (0x6B, "NumpadAdd", "Num +", "Num +"),
    (0x6D, "NumpadSubtract", "Num -", "Num -"),
    (0x6E, "NumpadDecimal", "Num ,", "Num ."),
    (0x6F, "NumpadDivide", "Num /", "Num /"),
    (0x90, "NumLock", "Num", "Num Lock"),
    (0x91, "ScrollLock", "Rollen", "Scroll Lock"),
];

/// Punctuation keys; their label depends on the keyboard layout.
const OEM: &[(u16, &str)] = &[
    (0xBA, "Semicolon"),
    (0xBB, "Equal"),
    (0xBC, "Comma"),
    (0xBD, "Minus"),
    (0xBE, "Period"),
    (0xBF, "Slash"),
    (0xC0, "Backquote"),
    (0xDB, "BracketLeft"),
    (0xDC, "Backslash"),
    (0xDD, "BracketRight"),
    (0xDE, "Quote"),
];

fn code_name(vk: u16) -> Option<String> {
    match vk {
        0x30..=0x39 => Some(format!("Digit{}", vk - 0x30)),
        0x41..=0x5A => Some(format!("Key{}", char::from(vk as u8))),
        0x60..=0x69 => Some(format!("Numpad{}", vk - 0x60)),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        _ => NAMED
            .iter()
            .find(|k| k.0 == vk)
            .map(|k| k.1)
            .or_else(|| OEM.iter().find(|k| k.0 == vk).map(|k| k.1))
            .map(str::to_owned),
    }
}

fn vk_of(name: &str) -> Option<u16> {
    (0x08..=0xDE).find(|&vk| code_name(vk).as_deref() == Some(name))
}

/// The stored form, e.g. `control+alt+Escape`. `None` for keys that cannot be a hotkey.
pub fn to_config(key: KeyStroke) -> Option<String> {
    let mut out = String::new();
    for (held, name) in [
        (key.ctrl, "control+"),
        (key.alt, "alt+"),
        (key.shift, "shift+"),
        (key.win, "super+"),
    ] {
        if held {
            out.push_str(name);
        }
    }
    out.push_str(&code_name(key.vk)?);
    Some(out)
}

pub fn parse(config: &str) -> Option<KeyStroke> {
    let mut key = KeyStroke::default();
    for part in config.split('+') {
        match part {
            "control" => key.ctrl = true,
            "alt" => key.alt = true,
            "shift" => key.shift = true,
            "super" => key.win = true,
            name => key.vk = vk_of(name)?,
        }
    }
    (key.vk != 0).then_some(key)
}

fn key_label(key: KeyStroke, german: bool) -> String {
    let pick = |de: &str, en: &str| if german { de } else { en }.to_owned();
    match key.vk {
        0x10 | 0xA0 | 0xA1 => pick("Umschalt", "Shift"),
        0x11 | 0xA2 | 0xA3 => pick("Strg", "Ctrl"),
        0x12 | 0xA4 | 0xA5 => pick("Alt", "Alt"),
        0x5B | 0x5C => pick("Win", "Win"),
        0x30..=0x39 | 0x41..=0x5A => char::from(key.vk as u8).to_string(),
        0x60..=0x69 => format!("Num {}", key.vk - 0x60),
        0x70..=0x87 => format!("F{}", key.vk - 0x6F),
        vk => NAMED
            .iter()
            .find(|k| k.0 == vk)
            .map(|k| pick(k.2, k.3))
            .or_else(|| system::key_name(key))
            .unwrap_or_else(|| format!("VK {vk:02X}")),
    }
}

/// Human readable, e.g. `Strg+Alt+Esc`.
pub fn label(key: KeyStroke, german: bool) -> String {
    let pick = |de, en| if german { de } else { en };
    let mut parts = Vec::new();
    if key.ctrl {
        parts.push(pick("Strg", "Ctrl").to_owned());
    }
    if key.alt {
        parts.push("Alt".to_owned());
    }
    if key.shift {
        parts.push(pick("Umschalt", "Shift").to_owned());
    }
    if key.win {
        parts.push("Win".to_owned());
    }
    if key.vk != 0 {
        parts.push(key_label(key, german));
    }
    parts.join("+")
}

pub fn label_of(config: &str, german: bool) -> String {
    parse(config).map_or_else(|| config.to_owned(), |k| label(k, german))
}

/// The function a global hotkey triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
    Toggle,
    Record,
    Pause,
    Stop,
    Macro(u64),
}

pub fn get(settings: &Settings, owner: Owner) -> Option<&str> {
    let value = match owner {
        Owner::Toggle => settings.hotkeys.toggle.as_str(),
        Owner::Record => settings.hotkeys.record.as_str(),
        Owner::Stop => settings.hotkeys.stop.as_str(),
        Owner::Pause => settings.hotkeys.pause.as_str(),
        Owner::Macro(id) => settings
            .macros
            .iter()
            .find(|m| m.id == id)?
            .hotkey
            .as_deref()?,
    };
    (!value.is_empty()).then_some(value)
}

pub fn set(settings: &mut Settings, owner: Owner, value: Option<String>) {
    match owner {
        Owner::Toggle => settings.hotkeys.toggle = value.unwrap_or_default(),
        Owner::Record => settings.hotkeys.record = value.unwrap_or_default(),
        Owner::Stop => settings.hotkeys.stop = value.unwrap_or_default(),
        Owner::Pause => settings.hotkeys.pause = value.unwrap_or_default(),
        Owner::Macro(id) => {
            if let Some(m) = settings.macros.iter_mut().find(|m| m.id == id) {
                m.hotkey = value;
            }
        }
    }
}

fn owners(settings: &Settings) -> impl Iterator<Item = Owner> + '_ {
    // The emergency stop comes first so nothing else can take its combination.
    [Owner::Stop, Owner::Toggle, Owner::Record, Owner::Pause]
        .into_iter()
        .chain(settings.macros.iter().map(|m| Owner::Macro(m.id)))
}

/// True if `key` is one of the app's own hotkeys, so sending it would trigger it.
pub fn is_app_hotkey(settings: &Settings, key: KeyStroke) -> bool {
    owners(settings).any(|o| {
        get(settings, o).and_then(parse).is_some_and(|h| {
            (h.vk, h.ctrl, h.alt, h.shift, h.win) == (key.vk, key.ctrl, key.alt, key.shift, key.win)
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejected {
    Reserved,
    NeedsModifier,
    Taken(Owner),
    ClickerPressesIt,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    AltGr,
    Common,
}

pub fn check(
    settings: &Settings,
    owner: Owner,
    key: KeyStroke,
) -> Result<Option<Warning>, Rejected> {
    let plain = !key.ctrl && !key.alt && !key.shift;
    let reserved = key.win
        || (key.vk == 0x7B && plain) // F12
        || (key.vk == 0x2E && key.ctrl && key.alt)
        || (key.vk == 0x09 && key.alt)
        || (key.vk == 0x73 && key.alt) // Alt+F4
        || (key.vk == 0x1B && key.ctrl && !key.alt)
        || key.vk == 0x2C;
    if reserved {
        return Err(Rejected::Reserved);
    }
    let types_text = matches!(key.vk, 0x08 | 0x09 | 0x0D | 0x20 | 0x30..=0x39 | 0x41..=0x5A)
        || OEM.iter().any(|k| k.0 == key.vk);
    if types_text && !key.ctrl && !key.alt {
        return Err(Rejected::NeedsModifier);
    }
    let Some(config) = to_config(key) else {
        return Err(Rejected::Unsupported);
    };
    if let Some(other) =
        owners(settings).find(|&o| o != owner && get(settings, o) == Some(config.as_str()))
    {
        return Err(Rejected::Taken(other));
    }
    if let Some(profile) = settings.profiles.get(settings.active_profile)
        && let Target::Key(sent) = profile.clicker.target
        && (sent.vk, sent.ctrl, sent.alt, sent.shift) == (key.vk, key.ctrl, key.alt, key.shift)
    {
        return Err(Rejected::ClickerPressesIt);
    }
    if key.ctrl && key.alt && types_text {
        return Ok(Some(Warning::AltGr));
    }
    if key.ctrl
        && !key.alt
        && !key.shift
        && b"CVXZYASFPNOWT".iter().any(|&c| u16::from(c) == key.vk)
    {
        return Ok(Some(Warning::Common));
    }
    Ok(None)
}

/// Keeps the OS registrations in step with the settings.
pub struct Service {
    manager: Option<GlobalHotKeyManager>,
    registered: HashMap<u32, (HotKey, Owner)>,
    refused: Vec<Owner>,
    wanted: Vec<(Owner, String)>,
}

impl Service {
    /// Must be created on the thread that runs the window event loop.
    pub fn new() -> Self {
        Self {
            manager: GlobalHotKeyManager::new().ok(),
            registered: HashMap::new(),
            refused: Vec::new(),
            wanted: Vec::new(),
        }
    }

    /// Registers what the settings ask for. `suspended` releases everything,
    /// so that a key field can capture a combination that is already in use.
    /// `retry` tries refused combinations again.
    pub fn sync(&mut self, settings: &Settings, suspended: bool, retry: bool) {
        let wanted: Vec<(Owner, String)> = if suspended {
            Vec::new()
        } else {
            owners(settings)
                .filter_map(|o| Some((o, get(settings, o)?.to_owned())))
                .collect()
        };
        if wanted == self.wanted && !(retry && !self.refused.is_empty()) {
            return;
        }
        if let Some(manager) = &self.manager {
            for (hotkey, _) in self.registered.values() {
                let _ = manager.unregister(*hotkey);
            }
        }
        self.registered.clear();
        if !suspended {
            self.refused.clear();
        }
        for (owner, config) in &wanted {
            let done = self
                .manager
                .as_ref()
                .zip(config.parse::<HotKey>().ok())
                .is_some_and(|(manager, hotkey)| {
                    let ok = manager.register(hotkey).is_ok();
                    if ok {
                        self.registered.insert(hotkey.id(), (hotkey, *owner));
                    }
                    ok
                });
            if !done {
                self.refused.push(*owner);
            }
        }
        self.wanted = wanted;
    }

    pub fn owner(&self, id: u32) -> Option<Owner> {
        self.registered.get(&id).map(|(_, owner)| *owner)
    }

    pub fn refused(&self) -> &[Owner] {
        &self.refused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(config: &str) -> KeyStroke {
        parse(config).unwrap()
    }

    #[test]
    fn every_named_key_round_trips_and_registers() {
        for vk in 0x08..=0xDE {
            let Some(name) = code_name(vk) else { continue };
            assert_eq!(vk_of(&name), Some(vk), "{name}");
            let key = KeyStroke {
                vk,
                ctrl: true,
                alt: true,
                ..KeyStroke::default()
            };
            let config = to_config(key).unwrap();
            assert_eq!(parse(&config), Some(key), "{config}");
            assert!(
                config.parse::<HotKey>().is_ok(),
                "global_hotkey rejects {config}"
            );
        }
    }

    #[test]
    fn labels_are_localized() {
        assert_eq!(label_of("control+alt+Escape", true), "Strg+Alt+Esc");
        assert_eq!(label_of("control+shift+Digit1", false), "Ctrl+Shift+1");
    }

    #[test]
    fn checks_hotkey_candidates() {
        let s = Settings::default();
        let check = |c: &str| check(&s, Owner::Macro(1), stroke(c));
        assert_eq!(check("F12"), Err(Rejected::Reserved));
        assert_eq!(check("super+KeyA"), Err(Rejected::Reserved));
        assert_eq!(check("KeyA"), Err(Rejected::NeedsModifier));
        assert_eq!(check("F6"), Err(Rejected::Taken(Owner::Toggle)));
        assert_eq!(check("control+alt+Digit1"), Ok(Some(Warning::AltGr)));
        assert_eq!(check("control+KeyC"), Ok(Some(Warning::Common)));
        assert_eq!(check("control+shift+Digit1"), Ok(None));
    }
}
