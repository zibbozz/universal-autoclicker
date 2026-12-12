//! Persisted data model: settings, clicker profiles and macros.

use serde::{Deserialize, Serialize};

pub const MIN_INTERVAL_MS: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

/// A keyboard key identified by virtual key and scan code, plus modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyStroke {
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PressMode {
    Click,
    Double,
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Mouse(MouseButton),
    Key(KeyStroke),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Limit {
    None,
    Count(u64),
    Seconds(u64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClickerConfig {
    pub target: Target,
    pub double: bool,
    pub interval_ms: u64,
    pub jitter_ms: u64,
    pub use_positions: bool,
    pub positions: Vec<Point>,
    pub limit: Limit,
    pub start_delay_ms: u64,
    /// How long a button or key stays down per press.
    pub press_ms: u64,
}

/// Longer than one frame at 30 fps. Games that read the key state once per
/// frame miss presses that are shorter than a frame.
pub const DEFAULT_PRESS_MS: u64 = 40;
/// A short interval cuts the press down to this at most.
const SHORT_PRESS_MS: u64 = 10;

impl ClickerConfig {
    /// The press length actually used. It leaves the release before the next
    /// press at least as long, so that presses do not merge into one.
    pub fn press_duration_ms(&self) -> u64 {
        let phases = if self.double { 4 } else { 2 };
        let shortest = self
            .interval_ms
            .max(MIN_INTERVAL_MS)
            .saturating_sub(self.jitter_ms);
        self.press_ms.min((shortest / phases).max(SHORT_PRESS_MS))
    }
}

impl Default for ClickerConfig {
    fn default() -> Self {
        Self {
            target: Target::Mouse(MouseButton::Left),
            double: false,
            interval_ms: 100,
            jitter_ms: 0,
            use_positions: false,
            positions: Vec::new(),
            limit: Limit::None,
            start_delay_ms: 0,
            press_ms: DEFAULT_PRESS_MS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ActionKind {
    Click {
        button: MouseButton,
        mode: PressMode,
        /// `None` clicks at the current cursor position.
        pos: Option<Point>,
    },
    Key {
        key: KeyStroke,
        mode: PressMode,
    },
    Wait {
        ms: u64,
        jitter_ms: u64,
    },
    Move {
        to: Point,
        duration_ms: u64,
    },
    /// Wheel notches. Positive is up / right.
    Scroll {
        vertical: i32,
        horizontal: i32,
    },
    Text {
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub enabled: bool,
    pub kind: ActionKind,
}

impl Action {
    pub fn new(kind: ActionKind) -> Self {
        Self {
            enabled: true,
            kind,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Macro {
    pub id: u64,
    pub name: String,
    pub actions: Vec<Action>,
    /// 0 repeats until stopped.
    pub repeat: u32,
    /// Playback speed factor. Wait and move durations are divided by it.
    pub speed: f32,
    /// Global shortcut in `global_hotkey` syntax, e.g. `control+alt+Digit1`.
    pub hotkey: Option<String>,
}

impl Default for Macro {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            actions: Vec::new(),
            repeat: 1,
            speed: 1.0,
            hotkey: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub clicker: ClickerConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    System,
    German,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Motion {
    #[default]
    System,
    On,
    Reduced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeChoice {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle: String,
    pub record: String,
    pub stop: String,
    pub pause: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            toggle: "F6".into(),
            record: "F9".into(),
            stop: "control+alt+Escape".into(),
            pause: "F7".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub theme: ThemeChoice,
    pub motion: Motion,
    pub hotkeys: Hotkeys,
    pub record_mouse_path: bool,
    pub close_to_tray: bool,
    pub always_on_top: bool,
    /// The "still running" notification is shown only once.
    pub tray_hint_shown: bool,
    /// Shows every clicker option instead of the compact form.
    pub clicker_expert: bool,
    /// The clicker runs only while its hotkey is held instead of toggling.
    pub hold_to_click: bool,
    pub profiles: Vec<Profile>,
    pub active_profile: usize,
    pub macros: Vec<Macro>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: ThemeChoice::default(),
            motion: Motion::default(),
            hotkeys: Hotkeys::default(),
            record_mouse_path: false,
            close_to_tray: true,
            always_on_top: false,
            tray_hint_shown: false,
            clicker_expert: false,
            hold_to_click: false,
            profiles: vec![Profile {
                name: "Standard".into(),
                clicker: ClickerConfig::default(),
            }],
            active_profile: 0,
            macros: Vec::new(),
        }
    }
}

impl Settings {
    /// Repairs values a hand-edited config file could break.
    pub fn normalize(&mut self) {
        // Settings from before the pause hotkey may already use its default key.
        let pause = self.hotkeys.pause.as_str();
        if [
            &self.hotkeys.toggle,
            &self.hotkeys.record,
            &self.hotkeys.stop,
        ]
        .into_iter()
        .any(|h| h == pause)
            || self
                .macros
                .iter()
                .any(|m| m.hotkey.as_deref() == Some(pause))
        {
            self.hotkeys.pause.clear();
        }
        if self.profiles.is_empty() {
            self.profiles = Self::default().profiles;
        }
        self.active_profile = self.active_profile.min(self.profiles.len() - 1);
        for profile in &mut self.profiles {
            profile.clicker.interval_ms = profile.clicker.interval_ms.max(MIN_INTERVAL_MS);
            profile.clicker.press_ms = profile.clicker.press_ms.clamp(1, 1000);
        }
        let mut seen = std::collections::HashSet::new();
        let mut next = self.macros.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        for m in &mut self.macros {
            if !seen.insert(m.id) {
                m.id = next;
                seen.insert(next);
                next += 1;
            }
            if !m.speed.is_finite() || m.speed <= 0.0 {
                m.speed = 1.0;
            }
            m.speed = m.speed.clamp(0.1, 10.0);
        }
    }

    pub fn next_macro_id(&self) -> u64 {
        self.macros.iter().map(|m| m.id).max().unwrap_or(0) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_press_leaves_room_for_the_release() {
        let mut c = ClickerConfig::default();
        assert_eq!(c.press_duration_ms(), 40);
        c.interval_ms = 50;
        assert_eq!(c.press_duration_ms(), 25);
        c.jitter_ms = 10;
        assert_eq!(c.press_duration_ms(), 20);
        c.double = true;
        assert_eq!(c.press_duration_ms(), 10);
        c.interval_ms = 1;
        assert_eq!(c.press_duration_ms(), 10);
        c.press_ms = 5;
        assert_eq!(c.press_duration_ms(), 5);
    }

    #[test]
    fn normalize_repairs_broken_config() {
        let mut s: Settings = serde_json::from_str(
            r#"{"profiles":[],"active_profile":7,
                "macros":[{"id":1,"speed":0.0},{"id":1,"speed":99.0}]}"#,
        )
        .unwrap();
        s.normalize();
        assert_eq!(s.profiles.len(), 1);
        assert_eq!(s.active_profile, 0);
        assert_ne!(s.macros[0].id, s.macros[1].id);
        assert_eq!(s.macros[0].speed, 1.0);
        assert_eq!(s.macros[1].speed, 10.0);
    }

    #[test]
    fn old_settings_keep_their_f7() {
        let old = r#"{"hotkeys":{"toggle":"F6","record":"F9","stop":"control+alt+Escape"}}"#;
        let mut s: Settings = serde_json::from_str(old).unwrap();
        s.normalize();
        assert_eq!(s.hotkeys.pause, "F7");
        let used = r#"{"macros":[{"id":1,"hotkey":"F7"}]}"#;
        let mut s: Settings = serde_json::from_str(used).unwrap();
        s.normalize();
        assert_eq!(s.hotkeys.pause, "");
        assert_eq!(s.macros[0].hotkey.as_deref(), Some("F7"));
    }

    #[test]
    fn settings_round_trip() {
        let mut s = Settings::default();
        s.macros.push(Macro {
            id: 1,
            actions: vec![Action::new(ActionKind::Text {
                text: "ä\n".into()
            })],
            ..Macro::default()
        });
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
    }
}
