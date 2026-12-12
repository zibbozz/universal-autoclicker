//! Application state and everything that happens without the window being drawn.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, ViewportCommand, WindowLevel};
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton as TrayButton, MouseButtonState, TrayIconEvent};

use super::selection::Selection;
use super::{theme, tray};
use crate::engine::{Engine, Job, JobId, Status};
use crate::hotkeys::{self, Owner, Rejected, Warning};
use crate::icon::Mark;
use crate::model::{
    Action, ActionKind, ClickerConfig, KeyStroke, Language, Limit, Macro, Motion, Point, Profile,
    Settings, Target, ThemeChoice,
};
use crate::recorder::{self, RawEvent};
use crate::storage;
use crate::win::hooks::{HookEvent, Mode, Session};
use crate::win::overlay::Overlay;
use crate::win::system;

const SAVE_DELAY: Duration = Duration::from_millis(500);
const UNDO_LIMIT: usize = 50;

pub const MIN_WIDTH: f32 = 420.0;
pub const MIN_HEIGHT: f32 = 560.0;
/// Limits of the window height in the compact clicker view.
const MIN_COMPACT: f32 = 300.0;
const MAX_COMPACT: f32 = 720.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum View {
    Clicker,
    Macros,
    Editor(u64),
    Settings,
    Licenses,
}

pub enum Msg {
    Hotkey(u32),
    Menu(String),
    TrayClick,
    Show,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyField {
    ClickerKey,
    Action(u64, usize),
    Hotkey(Owner),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PickTarget {
    NewPosition,
    Position(usize),
    Action(u64, usize),
}

pub struct Recording {
    session: Session,
    pub macro_id: u64,
    before: Vec<Action>,
    after: Vec<Action>,
    events: Vec<RawEvent>,
    created: bool,
    pub started: Instant,
    converted: Option<Instant>,
    dirty: bool,
}

pub enum Capture {
    Record(Box<Recording>),
    Pick {
        session: Session,
        target: PickTarget,
        /// Removed with the capture, whatever ends it.
        overlay: Option<Overlay>,
    },
    Key {
        session: Session,
        field: KeyField,
    },
}

pub enum Undo {
    Actions(u64, Vec<Action>),
    Macro(usize, Box<Macro>),
    Profile(usize, Box<Profile>),
    Clicker(usize, Box<ClickerConfig>),
    Position(usize, usize, Point),
}

pub struct Toast {
    pub text: String,
    pub undo: Option<Undo>,
    pub until: Instant,
    pub born: Instant,
}

/// The message below a key field after a refused or risky choice.
pub struct FieldNote {
    pub field: KeyField,
    pub error: bool,
    pub text: String,
    /// Offers to take the combination away from its current owner.
    pub take_over: Option<(Owner, KeyStroke)>,
}

/// Why a start is not possible.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Blocked {
    EmergencyStop,
    NoPositions,
    NoKey,
    NoActions,
    Incomplete { count: usize, first: usize },
}

#[derive(Default)]
pub struct Editor {
    pub selection: Selection,
    pub expanded: Option<usize>,
    /// Start indices of opened mouse path groups.
    pub open_groups: HashSet<usize>,
    /// First index and length of the dragged rows.
    pub drag: Option<(usize, usize)>,
    pub follow: bool,
    pub scroll_to: Option<usize>,
    pub rename: Option<String>,
    pub rename_focus: bool,
    /// Index and time of rows that should flash.
    pub flash: Option<(usize, usize, Instant)>,
    pub history: Vec<Vec<Action>>,
}

pub struct App {
    pub settings: Settings,
    saved: Settings,
    dirty_since: Option<Instant>,
    path: PathBuf,
    pub save_failed: bool,
    pub load_failed: bool,

    pub view: View,
    pub view_since: Instant,
    /// What the header's start button refers to; `None` is the clicker.
    pub target: Option<u64>,
    pub editor: Editor,
    pub profile_rename: Option<String>,
    /// Marked entries of the clicker's position list.
    pub marked_positions: Selection,

    pub engine: Engine,
    pub running: Option<JobId>,
    pub paused: bool,
    /// The running clicker stops when its hotkey is let go.
    pub held_run: bool,
    stop_requested: bool,
    pub capture: Option<Capture>,
    pub toast: Option<Toast>,
    pub note: Option<FieldNote>,
    pub hotkeys: hotkeys::Service,

    rx: Receiver<Msg>,
    tray: Option<tray::Tray>,
    pub hidden: bool,
    quitting: bool,
    focused: bool,
    applied: Option<(ThemeChoice, Motion)>,
    on_top: Option<bool>,
    /// The window made room for the pick overlay and has to come back.
    pick_hid: bool,
    /// Height the compact clicker view lacks (negative: has to spare).
    pub overflow: Option<f32>,
    /// Height the window was last fitted to, and the one to give back.
    fitted: Option<f32>,
    full_height: f32,
    pub german: bool,
    system_german: bool,
    system_motion: bool,
    light_taskbar: bool,
    checked_system: Instant,
    pub title: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, instance: system::Instance) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::install(&ctx);
        // The event loop exists by now, so this undoes its registration.
        system::release_raw_keyboard();

        let (tx, rx) = channel();
        install_handlers(&ctx, &tx, instance);

        let path = storage::config_path();
        let (settings, backup) = storage::load(&path);

        // The worker may report a thousand times a second; draw at most 30.
        let last = Arc::new(AtomicU64::new(0));
        let epoch = Instant::now();
        let engine_ctx = ctx.clone();
        let engine = Engine::new(move || {
            let now = epoch.elapsed().as_millis() as u64;
            if now.saturating_sub(last.load(Ordering::Relaxed)) >= 33 {
                last.store(now, Ordering::Relaxed);
                engine_ctx.request_repaint();
            } else {
                engine_ctx.request_repaint_after(Duration::from_millis(33));
            }
        });

        let system_german = sys_locale::get_locale().is_some_and(|l| l.starts_with("de"));
        let mut app = Self {
            saved: settings.clone(),
            settings,
            dirty_since: None,
            path,
            save_failed: false,
            load_failed: backup.is_some(),
            view: View::Clicker,
            view_since: Instant::now(),
            target: None,
            editor: Editor::default(),
            profile_rename: None,
            marked_positions: Selection::default(),
            engine,
            running: None,
            paused: false,
            held_run: false,
            stop_requested: false,
            capture: None,
            toast: None,
            note: None,
            hotkeys: hotkeys::Service::new(),
            rx,
            tray: tray::Tray::new(),
            hidden: false,
            quitting: false,
            focused: true,
            applied: None,
            on_top: None,
            pick_hid: false,
            overflow: None,
            fitted: None,
            full_height: 0.0,
            german: system_german,
            system_german,
            system_motion: system::animations_enabled(),
            light_taskbar: system::taskbar_is_light(),
            checked_system: Instant::now(),
            title: String::new(),
        };
        app.hotkeys.sync(&app.settings, false, false);
        app.update_language();
        app.update_tray();
        app
    }

    pub fn t(&self, de: &'static str, en: &'static str) -> &'static str {
        if self.german { de } else { en }
    }

    fn update_language(&mut self) {
        self.german = match self.settings.language {
            Language::System => self.system_german,
            Language::German => true,
            Language::English => false,
        };
    }

    fn window_level(&self) -> WindowLevel {
        if self.settings.always_on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        }
    }

    /// The compact clicker view shrinks the window to its content; every other
    /// view gets the previous height back. A manual resize stays until the
    /// content changes.
    pub fn fit_window(&mut self, ctx: &egui::Context, size: egui::Vec2) {
        let overflow = self.overflow.take();
        if ctx.input(|i| i.viewport().maximized == Some(true)) {
            return;
        }
        let compact = self.view == View::Clicker && !self.settings.clicker_expert;
        let min = |height| ViewportCommand::MinInnerSize(egui::vec2(MIN_WIDTH, height));
        if compact {
            let Some(overflow) = overflow else { return };
            let wanted = (size.y + overflow).round().clamp(MIN_COMPACT, MAX_COMPACT);
            if self.fitted.is_none() {
                self.full_height = size.y;
                ctx.send_viewport_cmd(min(MIN_COMPACT));
            }
            if self.fitted != Some(wanted) {
                self.fitted = Some(wanted);
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(size.x, wanted)));
            }
        } else if self.fitted.take().is_some() {
            let height = self.full_height.max(MIN_HEIGHT);
            ctx.send_viewport_cmd(min(MIN_HEIGHT));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(size.x, height)));
        }
    }

    fn apply_appearance(&mut self, ctx: &egui::Context) {
        self.update_language();
        if self.on_top != Some(self.settings.always_on_top) {
            self.on_top = Some(self.settings.always_on_top);
            let level = self.window_level();
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        }
        let wanted = (self.settings.theme, self.settings.motion);
        if self.applied == Some(wanted) {
            return;
        }
        let (preference, window) = match wanted.0 {
            ThemeChoice::System => (
                egui::ThemePreference::System,
                egui::SystemTheme::SystemDefault,
            ),
            ThemeChoice::Dark => (egui::ThemePreference::Dark, egui::SystemTheme::Dark),
            ThemeChoice::Light => (egui::ThemePreference::Light, egui::SystemTheme::Light),
        };
        ctx.set_theme(preference);
        ctx.send_viewport_cmd(ViewportCommand::SetTheme(window));
        let animate = match wanted.1 {
            Motion::System => self.system_motion,
            Motion::On => true,
            Motion::Reduced => false,
        };
        ctx.all_styles_mut(|s| s.animation_time = if animate { 0.12 } else { 0.0 });
        self.applied = Some(wanted);
    }

    pub fn set_view(&mut self, view: View) {
        if self.view == view {
            return;
        }
        if let View::Editor(id) = view {
            if !matches!(self.view, View::Editor(old) if old == id) {
                self.editor = Editor {
                    follow: true,
                    ..Editor::default()
                };
            }
            self.target = Some(id);
        }
        if view == View::Clicker {
            self.target = None;
        }
        if view == View::Macros && self.target.is_none() {
            self.target = self.settings.macros.first().map(|m| m.id);
        }
        self.cancel_key_capture();
        self.note = None;
        self.profile_rename = None;
        self.marked_positions.clear();
        self.view = view;
        self.view_since = Instant::now();
    }

    pub fn show_toast(&mut self, text: String, undo: Option<Undo>) {
        let seconds = if undo.is_some() { 8 } else { 5 };
        self.toast = Some(Toast {
            text,
            undo,
            until: Instant::now() + Duration::from_secs(seconds),
            born: Instant::now(),
        });
    }

    pub fn apply_undo(&mut self, undo: Undo) {
        // Restored entries move the others, so marks would point at wrong rows.
        self.marked_positions.clear();
        match undo {
            Undo::Actions(id, actions) => {
                if let Some(m) = self.macro_mut(id) {
                    m.actions = actions;
                    self.editor.selection.clear();
                    self.editor.expanded = None;
                }
            }
            Undo::Macro(index, m) => {
                let index = index.min(self.settings.macros.len());
                self.settings.macros.insert(index, *m);
            }
            Undo::Profile(index, profile) => {
                let index = index.min(self.settings.profiles.len());
                self.settings.profiles.insert(index, *profile);
                self.settings.active_profile = index;
            }
            Undo::Clicker(index, config) => {
                if let Some(p) = self.settings.profiles.get_mut(index) {
                    p.clicker = *config;
                }
            }
            Undo::Position(profile, index, point) => {
                if let Some(p) = self.settings.profiles.get_mut(profile) {
                    let index = index.min(p.clicker.positions.len());
                    p.clicker.positions.insert(index, point);
                }
            }
        }
    }

    pub fn macro_ref(&self, id: u64) -> Option<&Macro> {
        self.settings.macros.iter().find(|m| m.id == id)
    }

    pub fn macro_mut(&mut self, id: u64) -> Option<&mut Macro> {
        self.settings.macros.iter_mut().find(|m| m.id == id)
    }

    /// Remembers the action list so the change can be undone.
    pub fn remember(&mut self, id: u64) {
        if let Some(actions) = self.macro_ref(id).map(|m| m.actions.clone()) {
            if self.editor.history.len() >= UNDO_LIMIT {
                self.editor.history.remove(0);
            }
            self.editor.history.push(actions);
        }
    }

    pub fn new_macro(&mut self) -> u64 {
        let id = self.settings.next_macro_id();
        let prefix = self.t("Makro", "Macro");
        let name = (1..)
            .map(|n| format!("{prefix} {n}"))
            .find(|name| !self.settings.macros.iter().any(|m| &m.name == name))
            .unwrap_or_default();
        self.settings.macros.push(Macro {
            id,
            name,
            ..Macro::default()
        });
        id
    }

    pub fn duplicate_macro(&mut self, id: u64) {
        let Some(index) = self.settings.macros.iter().position(|m| m.id == id) else {
            return;
        };
        let mut copy = self.settings.macros[index].clone();
        copy.id = self.settings.next_macro_id();
        copy.name = format!("{} ({})", copy.name, self.t("Kopie", "copy"));
        copy.hotkey = None;
        self.settings.macros.insert(index + 1, copy);
    }

    pub fn delete_macro(&mut self, id: u64) {
        let Some(index) = self.settings.macros.iter().position(|m| m.id == id) else {
            return;
        };
        let m = self.settings.macros.remove(index);
        let text = if self.german {
            format!("Makro „{}“ gelöscht", m.name)
        } else {
            format!("Macro “{}” deleted", m.name)
        };
        if self.target == Some(id) {
            self.target = self.settings.macros.first().map(|m| m.id);
        }
        if self.view == View::Editor(id) {
            self.set_view(View::Macros);
        }
        self.show_toast(text, Some(Undo::Macro(index, Box::new(m))));
    }

    // ---- running ----------------------------------------------------------

    pub fn status(&self) -> Status {
        self.engine.status()
    }

    /// True while something runs that locks editing.
    pub fn busy(&self) -> bool {
        self.running.is_some()
            || matches!(
                self.capture,
                Some(Capture::Record(_) | Capture::Pick { .. })
            )
    }

    pub fn recording(&self) -> Option<&Recording> {
        match &self.capture {
            Some(Capture::Record(r)) => Some(r),
            _ => None,
        }
    }

    pub fn action_problem(&self, action: &Action) -> Option<&'static str> {
        match &action.kind {
            ActionKind::Key { key, .. } if key.vk == 0 => {
                Some(self.t("Keine Taste gewählt", "No key selected"))
            }
            ActionKind::Key { key, .. } if hotkeys::is_app_hotkey(&self.settings, *key) => {
                Some(self.t("Taste ist ein Hotkey der App", "Key is an app hotkey"))
            }
            ActionKind::Text { text } if text.is_empty() => {
                Some(self.t("Kein Text eingegeben", "No text entered"))
            }
            ActionKind::Move { to, .. } | ActionKind::Click { pos: Some(to), .. }
                if !system::on_screen(*to) =>
            {
                Some(self.t("Außerhalb aller Bildschirme", "Outside all screens"))
            }
            _ => None,
        }
    }

    /// Why the given target (`None` = clicker) cannot start.
    pub fn blocked(&self, target: Option<u64>) -> Option<Blocked> {
        if self.hotkeys.refused().contains(&Owner::Stop) || self.settings.hotkeys.stop.is_empty() {
            return Some(Blocked::EmergencyStop);
        }
        let Some(id) = target else {
            let c = &self.settings.profiles[self.settings.active_profile].clicker;
            if c.use_positions && c.positions.is_empty() {
                return Some(Blocked::NoPositions);
            }
            if matches!(c.target, Target::Key(k) if k.vk == 0) {
                return Some(Blocked::NoKey);
            }
            return None;
        };
        let m = self.macro_ref(id)?;
        if !m.actions.iter().any(|a| a.enabled) {
            return Some(Blocked::NoActions);
        }
        let mut broken = m
            .actions
            .iter()
            .enumerate()
            .filter(|(_, a)| a.enabled && self.action_problem(a).is_some())
            .map(|(i, _)| i);
        broken.next().map(|first| Blocked::Incomplete {
            count: broken.count() + 1,
            first,
        })
    }

    pub fn blocked_text(&self, blocked: Blocked) -> String {
        match blocked {
            Blocked::EmergencyStop => self.t(
                "Der Not-Stopp-Hotkey ist nicht aktiv. Ohne ihn lässt sich ein Lauf nicht sicher abbrechen.",
                "The emergency stop hotkey is not active. Without it a run cannot be stopped safely.",
            ).into(),
            Blocked::NoPositions => self.t(
                "Lege mindestens eine feste Position fest.",
                "Add at least one fixed position.",
            ).into(),
            Blocked::NoKey => self.t(
                "Wähle die Taste, die gedrückt werden soll.",
                "Choose the key to press.",
            ).into(),
            Blocked::NoActions => self.t(
                "Das Makro enthält keine aktiven Aktionen.",
                "The macro has no enabled actions.",
            ).into(),
            Blocked::Incomplete { count: 1, .. } => self.t(
                "1 Aktion ist unvollständig.",
                "1 action is incomplete.",
            ).into(),
            Blocked::Incomplete { count, .. } => if self.german {
                format!("{count} Aktionen sind unvollständig.")
            } else {
                format!("{count} actions are incomplete.")
            },
        }
    }

    /// Starts the clicker (`None`) or a macro.
    pub fn start(&mut self, ctx: &egui::Context, target: Option<u64>) {
        self.launch(ctx, target, None);
    }

    /// The clicker hotkey was pressed.
    fn clicker_hotkey(&mut self, ctx: &egui::Context) {
        // A held run may just have ended without this having noticed.
        self.check_finished();
        if !self.settings.hold_to_click {
            return self.toggle(ctx, None);
        }
        if self.running == Some(JobId::Clicker) {
            // A run started with the button still ends with the hotkey.
            if !self.held_run {
                self.stop_run();
            }
            return;
        }
        let Some(key) = hotkeys::get(&self.settings, Owner::Toggle).and_then(hotkeys::parse) else {
            return;
        };
        let clicker = &self.settings.profiles[self.settings.active_profile].clicker;
        // Sending the held key itself would look like letting go of it.
        if matches!(clicker.target, Target::Key(sent) if sent.vk == key.vk) {
            let text = self.t(
                "Beim Halten darf der Klicker nicht die Hotkey-Taste drücken.",
                "While holding, the clicker cannot press the hotkey's key.",
            );
            self.show_toast(text.into(), None);
            return;
        }
        self.launch(ctx, None, Some(key.vk));
    }

    fn launch(&mut self, ctx: &egui::Context, target: Option<u64>, while_held: Option<u16>) {
        if self.busy() {
            let what = match self.running {
                Some(JobId::Clicker) => self.t("Klicker", "Clicker").to_owned(),
                Some(JobId::Macro(id)) => {
                    let name = self.macro_ref(id).map_or("", |m| m.name.as_str());
                    format!("{} „{name}“", self.t("Makro", "Macro"))
                }
                None => self.t("Aufnahme", "Recording").to_owned(),
            };
            let text = format!("{}: {what}", self.t("Es läuft bereits", "Already running"));
            self.show_toast(text, None);
            return;
        }
        if let Some(blocked) = self.blocked(target) {
            let text = self.blocked_text(blocked);
            // A hidden window cannot show the reason, so Windows has to.
            let title = self.t("Start nicht möglich", "Cannot start");
            if self.hidden && !self.notify(title, &text) {
                self.show_window(ctx);
            }
            self.show_toast(text, None);
            return;
        }
        let job = match target {
            None => Job::Clicker(
                self.settings.profiles[self.settings.active_profile]
                    .clicker
                    .clone(),
            ),
            Some(id) => match self.macro_ref(id) {
                Some(m) => Job::Macro(m.clone()),
                None => return,
            },
        };
        self.cancel_key_capture();
        self.stop_requested = false;
        self.paused = false;
        self.editor.follow = true;
        self.running = Some(match &job {
            Job::Clicker(_) => JobId::Clicker,
            Job::Macro(m) => JobId::Macro(m.id),
        });
        self.held_run = while_held.is_some();
        match while_held {
            Some(key) => self.engine.start_while_held(job, key),
            None => self.engine.start(job),
        }
    }

    pub fn stop_run(&mut self) {
        self.stop_requested = true;
        self.engine.stop();
        self.running = None;
        self.paused = false;
    }

    /// True once a run is past its start delay, so it can be held.
    pub fn pausable(&self) -> bool {
        self.running.is_some() && self.status().started.is_some()
    }

    pub fn toggle_pause(&mut self) {
        if self.pausable() {
            self.paused = !self.paused;
            self.engine.set_paused(self.paused);
        }
    }

    pub fn stop_all(&mut self, ctx: &egui::Context) {
        self.stop_run();
        match self.capture {
            Some(Capture::Record(_)) => self.finish_recording(),
            Some(Capture::Pick { .. }) => self.end_pick(ctx),
            Some(Capture::Key { .. }) => self.cancel_key_capture(),
            None => {}
        }
    }

    pub fn toggle(&mut self, ctx: &egui::Context, target: Option<u64>) {
        let job = target.map_or(JobId::Clicker, JobId::Macro);
        if self.running == Some(job) {
            self.stop_run();
        } else {
            self.start(ctx, target);
        }
    }

    fn check_finished(&mut self) {
        let Some(job) = self.running else { return };
        if self.engine.active().is_some() {
            return;
        }
        let status = self.engine.status();
        self.running = None;
        self.paused = false;
        if job == JobId::Clicker && !self.stop_requested && !status.released {
            let clicker = &self.settings.profiles[self.settings.active_profile].clicker;
            if clicker.limit != Limit::None {
                let seconds = status.elapsed().as_secs_f32();
                let text = if self.german {
                    format!("Fertig: {} Klicks in {seconds:.1} s.", status.clicks)
                } else {
                    format!("Done: {} clicks in {seconds:.1} s.", status.clicks)
                };
                self.show_toast(text, None);
            }
        }
    }

    // ---- recording, picking, key capture ----------------------------------

    fn start_session(&mut self, ctx: &egui::Context, mode: Mode) -> Option<Session> {
        let ctx = ctx.clone();
        let session = Session::start(mode, move || ctx.request_repaint());
        if session.is_none() {
            let text = self.t(
                "Die Eingabe-Erfassung ließ sich nicht starten.",
                "Input capture could not be started.",
            );
            self.show_toast(text.into(), None);
        }
        session
    }

    pub fn toggle_recording(&mut self, ctx: &egui::Context) {
        if self.recording().is_some() {
            self.finish_recording();
        } else {
            let into = match self.view {
                View::Editor(id) => Some(id),
                _ => None,
            };
            self.start_recording(ctx, into);
        }
    }

    /// Records into the given macro, or into a new one.
    pub fn start_recording(&mut self, ctx: &egui::Context, into: Option<u64>) {
        if self.busy() {
            return;
        }
        self.cancel_key_capture();
        let ignore = [Owner::Toggle, Owner::Record, Owner::Pause, Owner::Stop]
            .into_iter()
            .chain(self.settings.macros.iter().map(|m| Owner::Macro(m.id)))
            .filter_map(|o| hotkeys::get(&self.settings, o).and_then(hotkeys::parse))
            .collect();
        let mode = Mode::Record {
            mouse_path: self.settings.record_mouse_path,
            ignore,
        };
        let Some(session) = self.start_session(ctx, mode) else {
            return;
        };
        let created = into.is_none();
        let id = into.unwrap_or_else(|| {
            let id = self.new_macro();
            let name = format!(
                "{} {}",
                self.t("Aufnahme", "Recording"),
                local_time(self.german)
            );
            if let Some(m) = self.macro_mut(id) {
                m.name = name;
            }
            id
        });
        let at = self
            .editor
            .selection
            .items()
            .last()
            .copied()
            .filter(|_| self.view == View::Editor(id));
        self.set_view(View::Editor(id));
        let mut before = self.macro_ref(id).map_or(Vec::new(), |m| m.actions.clone());
        let after = before.split_off(at.map_or(before.len(), |i| (i + 1).min(before.len())));
        self.editor.expanded = None;
        self.capture = Some(Capture::Record(Box::new(Recording {
            session,
            macro_id: id,
            before,
            after,
            events: Vec::new(),
            created,
            started: Instant::now(),
            converted: None,
            dirty: false,
        })));
    }

    pub fn finish_recording(&mut self) {
        let Some(Capture::Record(mut r)) = self.capture.take() else {
            return;
        };
        while let Some(event) = r.session.try_recv() {
            if let HookEvent::Raw(e) = event {
                r.events.push(e);
            }
        }
        let new = recorder::to_actions(&r.events);
        let (count, start) = (new.len(), r.before.len());
        if count == 0 {
            if r.created {
                self.settings.macros.retain(|m| m.id != r.macro_id);
                if self.view == View::Editor(r.macro_id) {
                    self.set_view(View::Macros);
                }
                self.target = self.settings.macros.first().map(|m| m.id);
            }
            let text = self.t("Nichts aufgenommen", "Nothing recorded");
            self.show_toast(text.into(), None);
            return;
        }
        let old: Vec<Action> = r.before.iter().chain(&r.after).cloned().collect();
        if let Some(m) = self.macro_mut(r.macro_id) {
            m.actions = r.before.into_iter().chain(new).chain(r.after).collect();
        }
        self.editor.history.push(old.clone());
        self.editor.selection.set(start, 1);
        self.editor.scroll_to = Some(start);
        let text = match (count, self.german) {
            (1, true) => "1 Aktion aufgenommen".to_owned(),
            (1, false) => "1 action recorded".to_owned(),
            (n, true) => format!("{n} Aktionen aufgenommen"),
            (n, false) => format!("{n} actions recorded"),
        };
        self.show_toast(text, Some(Undo::Actions(r.macro_id, old)));
    }

    pub fn start_pick(&mut self, ctx: &egui::Context, target: PickTarget) {
        if self.busy() {
            return;
        }
        self.cancel_key_capture();
        let Some(session) = self.start_session(ctx, Mode::PickPosition) else {
            return;
        };
        let hints = [
            self.t("Klick oder Enter: übernehmen", "Click or Enter: take it"),
            if target == PickTarget::NewPosition {
                self.t("Mit Umschalt: weitere Position", "With Shift: add more")
            } else {
                ""
            },
            self.t(
                "Pfeile: 1 px, mit Umschalt 10 px",
                "Arrows: 1 px, with Shift 10 px",
            ),
            self.t("Esc: beenden", "Esc: finish"),
        ];
        let hints = hints
            .into_iter()
            .filter(|h| !h.is_empty())
            .map(str::to_owned)
            .collect();
        let overlay = Overlay::show(self.markers(target), hints);
        // Hiding is safe only while the tray icon can bring the window back.
        if overlay.is_some() && self.tray.is_some() {
            self.pick_hid = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        }
        self.capture = Some(Capture::Pick {
            session,
            target,
            overlay,
        });
    }

    /// Positions the overlay shows: the list of the clicker.
    fn markers(&self, target: PickTarget) -> Vec<Point> {
        match target {
            PickTarget::Action(..) => Vec::new(),
            _ => self.settings.profiles[self.settings.active_profile]
                .clicker
                .positions
                .clone(),
        }
    }

    fn end_pick(&mut self, ctx: &egui::Context) {
        self.capture = None;
        if std::mem::take(&mut self.pick_hid) {
            self.show_window(ctx);
        }
        let level = self.window_level();
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
    }

    fn picked(&mut self, target: PickTarget, point: Point) {
        let profile = self.settings.active_profile;
        let positions = &mut self.settings.profiles[profile].clicker.positions;
        match target {
            PickTarget::NewPosition => positions.push(point),
            PickTarget::Position(i) => {
                if let Some(p) = positions.get_mut(i) {
                    *p = point;
                }
            }
            PickTarget::Action(id, i) => {
                self.remember(id);
                if let Some(a) = self.macro_mut(id).and_then(|m| m.actions.get_mut(i)) {
                    match &mut a.kind {
                        ActionKind::Click { pos, .. } => *pos = Some(point),
                        ActionKind::Move { to, .. } => *to = point,
                        _ => {}
                    }
                }
            }
        }
    }

    pub fn start_key_capture(&mut self, ctx: &egui::Context, field: KeyField) {
        if self.busy() {
            return;
        }
        self.cancel_key_capture();
        self.note = None;
        // Our own hotkeys must not fire while the user picks a combination.
        self.hotkeys.sync(&self.settings, true, false);
        match self.start_session(ctx, Mode::CaptureKey) {
            Some(session) => self.capture = Some(Capture::Key { session, field }),
            None => self.hotkeys.sync(&self.settings, false, false),
        }
    }

    pub fn cancel_key_capture(&mut self) {
        if matches!(self.capture, Some(Capture::Key { .. })) {
            self.capture = None;
        }
    }

    pub fn capturing(&self, field: KeyField) -> bool {
        matches!(&self.capture, Some(Capture::Key { field: f, .. }) if *f == field)
    }

    fn captured(&mut self, field: KeyField, key: KeyStroke) {
        match field {
            KeyField::ClickerKey => {
                let index = self.settings.active_profile;
                if hotkeys::is_app_hotkey(&self.settings, key) {
                    self.note = Some(FieldNote {
                        field,
                        error: true,
                        text: self
                            .t(
                                "Diese Taste ist ein Hotkey der App.",
                                "This key is an app hotkey.",
                            )
                            .into(),
                        take_over: None,
                    });
                } else {
                    self.settings.profiles[index].clicker.target = Target::Key(key);
                }
            }
            KeyField::Action(id, i) => {
                self.remember(id);
                if let Some(a) = self.macro_mut(id).and_then(|m| m.actions.get_mut(i))
                    && let ActionKind::Key { key: stored, .. } = &mut a.kind
                {
                    *stored = key;
                }
            }
            KeyField::Hotkey(owner) => self.assign_hotkey(owner, key),
        }
    }

    pub fn assign_hotkey(&mut self, owner: Owner, key: KeyStroke) {
        let field = KeyField::Hotkey(owner);
        let combo = hotkeys::label(key, self.german);
        match hotkeys::check(&self.settings, owner, key) {
            Ok(warning) => {
                hotkeys::set(&mut self.settings, owner, hotkeys::to_config(key));
                self.note = warning.map(|w| FieldNote {
                    field,
                    error: false,
                    text: match w {
                        Warning::AltGr => self.t(
                            "Strg+Alt entspricht AltGr und kann beim Tippen Zeichen auslösen.",
                            "Ctrl+Alt equals AltGr and can produce characters while typing.",
                        ).into(),
                        Warning::Common => if self.german {
                            format!("{combo} ist in vielen Programmen belegt und funktioniert dort dann nicht mehr.")
                        } else {
                            format!("{combo} is used by many programs and will stop working there.")
                        },
                    },
                    take_over: None,
                });
            }
            Err(rejected) => {
                let mut take_over = None;
                let text = match rejected {
                    Rejected::Reserved => {
                        if self.german {
                            format!("{combo} ist für Windows reserviert.")
                        } else {
                            format!("{combo} is reserved by Windows.")
                        }
                    }
                    Rejected::NeedsModifier => self
                        .t(
                            "Buchstaben, Ziffern und Leertaste brauchen Strg oder Alt dazu.",
                            "Letters, digits and Space need Ctrl or Alt.",
                        )
                        .into(),
                    Rejected::Taken(other) => {
                        // The emergency stop must never be left without a key.
                        if other != Owner::Stop {
                            take_over = Some((other, key));
                        }
                        let name = self.owner_name(other);
                        if self.german {
                            format!("Schon vergeben an „{name}“.")
                        } else {
                            format!("Already used by “{name}”.")
                        }
                    }
                    Rejected::ClickerPressesIt => self
                        .t(
                            "Diese Taste drückt der Klicker selbst.",
                            "The clicker presses this key itself.",
                        )
                        .into(),
                    Rejected::Unsupported => self
                        .t(
                            "Diese Taste kann kein Hotkey sein.",
                            "This key cannot be a hotkey.",
                        )
                        .into(),
                };
                self.note = Some(FieldNote {
                    field,
                    error: true,
                    text,
                    take_over,
                });
            }
        }
    }

    pub fn owner_name(&self, owner: Owner) -> String {
        match owner {
            Owner::Toggle => self.toggle_hotkey_label().into(),
            Owner::Record => self
                .t("Aufnahme starten/beenden", "Start/finish recording")
                .into(),
            Owner::Pause => self.t("Pausieren/fortsetzen", "Pause/resume").into(),
            Owner::Stop => self.t("Not-Stopp", "Emergency stop").into(),
            Owner::Macro(id) => self
                .macro_ref(id)
                .map_or_else(String::new, |m| m.name.clone()),
        }
    }

    pub fn toggle_hotkey_label(&self) -> &'static str {
        if self.settings.hold_to_click {
            self.t("Klicker (gedrückt halten)", "Clicker (hold)")
        } else {
            self.t("Klicker starten/stoppen", "Start/stop clicker")
        }
    }

    fn poll_capture(&mut self, ctx: &egui::Context) {
        match &mut self.capture {
            Some(Capture::Record(r)) => {
                while let Some(event) = r.session.try_recv() {
                    if let HookEvent::Raw(e) = event {
                        r.events.push(e);
                        r.dirty = true;
                    }
                }
                if r.dirty
                    && r.converted
                        .is_none_or(|c| c.elapsed() >= Duration::from_millis(100))
                {
                    r.dirty = false;
                    r.converted = Some(Instant::now());
                    let new = recorder::to_actions(&r.events);
                    let actions: Vec<Action> = r
                        .before
                        .iter()
                        .cloned()
                        .chain(new)
                        .chain(r.after.iter().cloned())
                        .collect();
                    let id = r.macro_id;
                    if let Some(m) = self.settings.macros.iter_mut().find(|m| m.id == id) {
                        m.actions = actions;
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Some(Capture::Pick { target, .. }) => {
                let target = *target;
                // Several picks can arrive between two frames.
                loop {
                    let event = match &self.capture {
                        Some(Capture::Pick { session, .. }) => session.try_recv(),
                        _ => None,
                    };
                    match event {
                        Some(HookEvent::PickedMore(point)) if target == PickTarget::NewPosition => {
                            self.picked(target, point);
                            let markers = self.markers(target);
                            if let Some(Capture::Pick {
                                overlay: Some(overlay),
                                ..
                            }) = &self.capture
                            {
                                overlay.set_markers(markers);
                            }
                        }
                        Some(HookEvent::Picked(point) | HookEvent::PickedMore(point)) => {
                            self.end_pick(ctx);
                            self.picked(target, point);
                        }
                        Some(HookEvent::Cancelled) => self.end_pick(ctx),
                        _ => break,
                    }
                }
                if self.capture.is_some() {
                    ctx.request_repaint_after(Duration::from_millis(33));
                }
            }
            Some(Capture::Key { session, field }) => {
                let (event, field) = (session.try_recv(), *field);
                match event {
                    Some(HookEvent::Captured(key)) => {
                        self.capture = None;
                        self.captured(field, key);
                    }
                    Some(HookEvent::Cancelled) => self.capture = None,
                    _ => {}
                }
            }
            None => {}
        }
    }

    // ---- window and tray --------------------------------------------------

    pub fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.cancel_key_capture();
        self.hidden = true;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        if !self.settings.tray_hint_shown {
            let title = self.t(
                "Universal Autoclicker läuft weiter",
                "Universal Autoclicker is still running",
            );
            let text = self.t(
                "Die Hotkeys bleiben aktiv. Beenden kannst du über das Symbol im Infobereich.",
                "Your hotkeys stay active. Quit from the icon in the notification area.",
            );
            self.settings.tray_hint_shown = self.notify(title, text);
        }
    }

    fn notify(&self, title: &str, text: &str) -> bool {
        self.tray.as_ref().is_some_and(|t| t.notify(title, text))
    }

    fn quit(&mut self, ctx: &egui::Context) {
        self.stop_all(ctx);
        self.quitting = true;
        // A hidden window does not process the close request.
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn handle(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Hotkey(id) => match self.hotkeys.owner(id) {
                Some(Owner::Stop) => self.stop_all(ctx),
                Some(Owner::Toggle) => self.clicker_hotkey(ctx),
                Some(Owner::Record) => self.toggle_recording(ctx),
                Some(Owner::Pause) => self.toggle_pause(),
                Some(Owner::Macro(id)) => self.toggle(ctx, Some(id)),
                None => {}
            },
            Msg::Show => self.show_window(ctx),
            Msg::TrayClick => {
                if self.hidden || ctx.input(|i| i.viewport().minimized == Some(true)) {
                    self.show_window(ctx);
                } else {
                    self.hide_window(ctx);
                }
            }
            Msg::Menu(id) => self.menu(ctx, &id),
        }
    }

    fn menu(&mut self, ctx: &egui::Context, id: &str) {
        match id {
            "open" => self.show_window(ctx),
            "clicker" => self.toggle(ctx, None),
            "record" => self.toggle_recording(ctx),
            "stop" => self.stop_all(ctx),
            "pause" => self.toggle_pause(),
            "macros" => {
                self.set_view(View::Macros);
                self.show_window(ctx);
            }
            "settings" => {
                self.set_view(View::Settings);
                self.show_window(ctx);
            }
            "quit" => self.quit(ctx),
            _ => {
                if let Some(id) = id.strip_prefix("macro:").and_then(|i| i.parse().ok()) {
                    self.start(ctx, Some(id));
                } else if let Some(index) = id
                    .strip_prefix("profile:")
                    .and_then(|i| i.parse::<usize>().ok())
                    && index < self.settings.profiles.len()
                    && !self.busy()
                {
                    self.settings.active_profile = index;
                }
            }
        }
    }

    fn update_tray(&mut self) {
        let german = self.german;
        let label = |c: &str| {
            if c.is_empty() {
                String::new()
            } else {
                hotkeys::label_of(c, german)
            }
        };
        let recording = self.recording().is_some();
        let estop_off = self.hotkeys.refused().contains(&Owner::Stop);
        let (mark, what) = if recording {
            (
                Mark::Record,
                self.t("Aufnahme läuft", "Recording").to_owned(),
            )
        } else if let Some(job) = self.running {
            let what = match job {
                JobId::Clicker => self.t("Klicker läuft", "Clicker running").to_owned(),
                JobId::Macro(id) => {
                    let name = self.macro_ref(id).map_or("", |m| m.name.as_str());
                    if german {
                        format!("Makro „{name}“ läuft")
                    } else {
                        format!("Macro “{name}” running")
                    }
                }
            };
            let what = if self.paused {
                format!("{what}, {}", self.t("pausiert", "paused"))
            } else {
                what
            };
            (Mark::Run, what)
        } else if estop_off {
            (
                Mark::Warn,
                self.t("Not-Stopp nicht aktiv", "Emergency stop not active")
                    .to_owned(),
            )
        } else {
            (Mark::None, self.t("Bereit", "Ready").to_owned())
        };
        let state = tray::State {
            german,
            mark,
            light_taskbar: self.light_taskbar,
            tooltip: format!("Universal Autoclicker – {what}"),
            clicker_running: self.running == Some(JobId::Clicker),
            macro_running: matches!(self.running, Some(JobId::Macro(_))),
            recording,
            paused: self.paused,
            pausable: self.pausable(),
            pause_key: label(&self.settings.hotkeys.pause),
            macros: self
                .settings
                .macros
                .iter()
                .map(|m| {
                    (
                        m.id,
                        m.name.clone(),
                        label(m.hotkey.as_deref().unwrap_or("")),
                    )
                })
                .collect(),
            profiles: self
                .settings
                .profiles
                .iter()
                .map(|p| p.name.clone())
                .collect(),
            active_profile: self.settings.active_profile,
            toggle_key: label(&self.settings.hotkeys.toggle),
            record_key: label(&self.settings.hotkeys.record),
            stop_key: label(&self.settings.hotkeys.stop),
        };
        if let Some(tray) = &mut self.tray {
            tray.update(state);
        }
    }

    // ---- saving -----------------------------------------------------------

    pub fn save_now(&mut self) {
        match storage::save(&self.path, &self.settings) {
            Ok(()) => {
                self.saved = self.settings.clone();
                self.save_failed = false;
                self.dirty_since = None;
            }
            Err(_) => {
                self.save_failed = true;
                self.dirty_since = None;
            }
        }
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        // A recording rewrites its macro constantly; save once it is done.
        if self.recording().is_some() || self.settings == self.saved {
            return;
        }
        let since = *self.dirty_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= SAVE_DELAY {
            self.save_now();
        } else {
            ctx.request_repaint_after(SAVE_DELAY);
        }
    }

    pub fn open_data_folder(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::process::Command::new("explorer").arg(dir).spawn();
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(ctx, msg);
        }
        self.apply_appearance(ctx);
        self.poll_capture(ctx);
        self.check_finished();

        let focused = ctx.input(|i| i.viewport().focused) != Some(false);
        let regained = focused && !self.focused;
        self.focused = focused;
        if !focused {
            self.cancel_key_capture();
        }
        let suspended = matches!(self.capture, Some(Capture::Key { .. }));
        self.hotkeys.sync(&self.settings, suspended, regained);

        if self.checked_system.elapsed() >= Duration::from_secs(5) {
            self.checked_system = Instant::now();
            self.light_taskbar = system::taskbar_is_light();
        }
        self.update_tray();
        self.autosave(ctx);

        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.settings.close_to_tray
            && self.tray.is_some()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_window(ctx);
        }
        if self.running.is_some() {
            let slow = self.hidden || self.paused;
            ctx.request_repaint_after(Duration::from_millis(if slow { 200 } else { 33 }));
        }
    }

    pub fn shutdown(&mut self) {
        self.engine.stop();
        if self.recording().is_some() {
            self.finish_recording();
        }
        self.capture = None;
        self.save_now();
        self.tray = None;
    }
}

fn install_handlers(ctx: &egui::Context, tx: &Sender<Msg>, instance: system::Instance) {
    // Each handler forwards to the channel and wakes the event loop, which also
    // works while the window is hidden.
    let sender = |ctx: &egui::Context, tx: &Sender<Msg>| {
        let (ctx, tx) = (ctx.clone(), tx.clone());
        move |msg: Msg| {
            let _ = tx.send(msg);
            ctx.request_repaint();
        }
    };
    let send = sender(ctx, tx);
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            send(Msg::Hotkey(e.id));
        }
    }));
    let send = sender(ctx, tx);
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| send(Msg::Menu(e.id.0)))));
    let send = sender(ctx, tx);
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: TrayButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = e
        {
            send(Msg::TrayClick);
        }
    }));
    let send = sender(ctx, tx);
    instance.on_second_start(move || send(Msg::Show));
}

fn local_time(german: bool) -> String {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    if german {
        format!(
            "{:02}.{:02}. {:02}:{:02}",
            t.wDay, t.wMonth, t.wHour, t.wMinute
        )
    } else {
        format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
        )
    }
}
