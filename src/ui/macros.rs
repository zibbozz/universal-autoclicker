//! Macro list and macro editor with its action list.

use std::time::Instant;

use eframe::egui::{
    self, Align, Align2, Key, Layout, Modifiers, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use egui_phosphor::regular as icons;

use super::app::{App, Editor, KeyField, PickTarget, Undo, View};
use super::clicker::time_field;
use super::selection;
use super::shell::duration;
use super::theme::{self, palette};
use super::widgets::{self, empty_state, form_row, form_row_width, hint, segmented};
use crate::engine::JobId;
use crate::hotkeys::{self, Owner};
use crate::model::{Action, ActionKind, KeyStroke, MouseButton, Point, PressMode};
use crate::win::input;

/// At least this many mouse moves in a row are shown as one group.
const GROUP_MIN: usize = 3;
const PARAM_LABEL: f32 = 88.0;

#[derive(Clone, Copy)]
struct Row {
    start: usize,
    len: usize,
    group: bool,
}

enum Edit {
    /// Sorted item indices.
    Enable(Vec<usize>, bool),
    Delete(Vec<usize>),
    Duplicate(Vec<usize>),
    /// Moves a block so that it starts before the item now at `to`.
    Move {
        from: usize,
        len: usize,
        to: usize,
    },
    Add(ActionKind),
}

fn rows(actions: &[Action], editor: &Editor) -> Vec<Row> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < actions.len() {
        let run = actions[i..]
            .iter()
            .take_while(|a| matches!(a.kind, ActionKind::Move { .. }))
            .count();
        if run >= GROUP_MIN && !editor.open_groups.contains(&i) {
            out.push(Row {
                start: i,
                len: run,
                group: true,
            });
            i += run;
        } else {
            let n = run.max(1);
            out.extend((i..i + n).map(|start| Row {
                start,
                len: 1,
                group: false,
            }));
            i += n;
        }
    }
    out
}

/// Where a moved block ends up.
fn move_block(actions: &mut Vec<Action>, from: usize, len: usize, to: usize) -> usize {
    if to >= from && to <= from + len {
        return from;
    }
    let block: Vec<Action> = actions.drain(from..from + len).collect();
    let to = if to > from { to - len } else { to };
    actions.splice(to..to, block);
    to
}

impl App {
    pub fn click_name(&self, button: MouseButton, mode: PressMode) -> String {
        let (noun, side) = match button {
            MouseButton::Left => (
                self.t("Linksklick", "Left click"),
                self.t("Linke Maustaste", "left button"),
            ),
            MouseButton::Right => (
                self.t("Rechtsklick", "Right click"),
                self.t("Rechte Maustaste", "right button"),
            ),
            MouseButton::Middle => (
                self.t("Mittelklick", "Middle click"),
                self.t("Mittlere Maustaste", "middle button"),
            ),
            MouseButton::X1 => (
                self.t("Seitentaste 1", "Side button 1"),
                self.t("Seitentaste 1", "side button 1"),
            ),
            MouseButton::X2 => (
                self.t("Seitentaste 2", "Side button 2"),
                self.t("Seitentaste 2", "side button 2"),
            ),
        };
        match (mode, self.german) {
            (PressMode::Click, _) => noun.to_owned(),
            (PressMode::Double, _) => {
                format!("{} {noun}", self.t("Doppel-", "Double")).replace("- ", "-")
            }
            (PressMode::Down, true) => format!("{side} drücken"),
            (PressMode::Up, true) => format!("{side} loslassen"),
            (PressMode::Down, false) => format!("Press {side}"),
            (PressMode::Up, false) => format!("Release {side}"),
        }
    }

    fn describe(&self, action: &Action) -> (&'static str, String, String) {
        let ms = |v| duration(v, self.german);
        match &action.kind {
            ActionKind::Click { button, mode, pos } => (
                icons::CURSOR_CLICK,
                self.click_name(*button, *mode),
                pos.map_or_else(
                    || self.t("am Mauszeiger", "at the pointer").to_owned(),
                    |p| format!("X {}  Y {}", p.x, p.y),
                ),
            ),
            ActionKind::Key { key, mode } => (
                icons::KEYBOARD,
                match mode {
                    PressMode::Click => self.t("Taste", "Key"),
                    PressMode::Double => self.t("Taste doppelt", "Key twice"),
                    PressMode::Down => self.t("Taste drücken", "Key down"),
                    PressMode::Up => self.t("Taste loslassen", "Key up"),
                }
                .to_owned(),
                hotkeys::label(*key, self.german),
            ),
            ActionKind::Wait {
                ms: wait,
                jitter_ms,
            } => (
                icons::TIMER,
                self.t("Warten", "Wait").to_owned(),
                if *jitter_ms > 0 {
                    format!("{} ± {}", ms(*wait), ms(*jitter_ms))
                } else {
                    ms(*wait)
                },
            ),
            ActionKind::Move { to, duration_ms } => (
                icons::ARROWS_OUT_CARDINAL,
                self.t("Mausbewegung", "Mouse move").to_owned(),
                format!("X {}  Y {}, {}", to.x, to.y, ms(*duration_ms)),
            ),
            ActionKind::Scroll {
                vertical,
                horizontal,
            } => {
                let mut parts = Vec::new();
                if *vertical != 0 {
                    let dir = if *vertical > 0 {
                        self.t("hoch", "up")
                    } else {
                        self.t("runter", "down")
                    };
                    parts.push(format!("{} {dir}", vertical.abs()));
                }
                if *horizontal != 0 {
                    let dir = if *horizontal > 0 {
                        self.t("rechts", "right")
                    } else {
                        self.t("links", "left")
                    };
                    parts.push(format!("{} {dir}", horizontal.abs()));
                }
                (
                    icons::MOUSE_SCROLL,
                    self.t("Scrollen", "Scroll").to_owned(),
                    parts.join(", "),
                )
            }
            ActionKind::Text { text } => {
                let mut short: String =
                    text.chars().take(24).collect::<String>().replace('\n', "↵");
                if text.chars().count() > 24 {
                    short.push('…');
                }
                (
                    icons::TEXT_T,
                    self.t("Text eingeben", "Type text").to_owned(),
                    format!("„{short}“"),
                )
            }
        }
    }

    // ---- list -------------------------------------------------------------

    pub fn macros_view(&mut self, ui: &mut Ui) {
        if self.settings.macros.is_empty() {
            let title = self.t("Noch keine Makros", "No macros yet");
            let body = self.t(
                "Nimm deine Eingaben auf oder stelle ein Makro aus einzelnen Aktionen zusammen.",
                "Record your input or build a macro from single actions.",
            );
            empty_state(ui, icons::CURSOR_CLICK, title, body, |ui| {
                let record = format!(
                    "{} {}",
                    icons::RECORD,
                    self.t("Aufnahme starten", "Start recording")
                );
                if ui.button(record).clicked() {
                    let ctx = ui.ctx().clone();
                    self.start_recording(&ctx, None);
                }
                if ui
                    .button(self.t("Leeres Makro erstellen", "Create empty macro"))
                    .clicked()
                {
                    self.create_and_open();
                }
            });
            return;
        }
        ui.add_space(16.0);
        ui.add_enabled_ui(!self.busy(), |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(format!(
                        "{} {}",
                        icons::PLUS,
                        self.t("Neues Makro", "New macro")
                    ))
                    .clicked()
                {
                    self.create_and_open();
                }
                if ui
                    .button(format!(
                        "{} {}",
                        icons::RECORD,
                        self.t("Aufnehmen", "Record")
                    ))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_recording(&ctx, None);
                }
            });
        });
        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("macros")
            .auto_shrink(false)
            .show(ui, |ui| {
                let ids: Vec<u64> = self.settings.macros.iter().map(|m| m.id).collect();
                for id in ids {
                    self.macro_row(ui, id);
                }
                ui.add_space(24.0);
            });
    }

    fn create_and_open(&mut self) {
        let id = self.new_macro();
        self.set_view(View::Editor(id));
        self.editor.rename = self.macro_ref(id).map(|m| m.name.clone());
        self.editor.rename_focus = true;
    }

    fn macro_row(&mut self, ui: &mut Ui, id: u64) {
        let Some(m) = self.macro_ref(id) else { return };
        let p = palette(ui);
        let name = m.name.clone();
        let hotkey = m.hotkey.clone();
        let total: u64 = m
            .actions
            .iter()
            .filter(|a| a.enabled)
            .map(|a| match a.kind {
                ActionKind::Wait { ms, .. } => ms,
                ActionKind::Move { duration_ms, .. } => duration_ms,
                _ => 0,
            })
            .sum();
        let total = duration((total as f32 / m.speed) as u64, self.german);
        let meta = match (m.actions.len(), self.german) {
            (0, _) => self.t("Keine Aktionen", "No actions").to_owned(),
            (1, true) => format!("1 Aktion, {total}"),
            (1, false) => format!("1 action, {total}"),
            (n, true) => format!("{n} Aktionen, {total}"),
            (n, false) => format!("{n} actions, {total}"),
        };

        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        let running = self.running == Some(JobId::Macro(id));
        let selected = self.target == Some(id);
        let fade = ui.ctx().animate_bool_with_time(
            egui::Id::unique(("macro_running", id)),
            running,
            widgets::anim(ui, 0.15),
        );
        let base = if selected {
            p.surface_3
        } else if ui.rect_contains_pointer(rect) {
            p.surface_2
        } else {
            p.bg
        };
        widgets::fill_row(ui, rect, theme::mix(base, p.accent_tint, fade));
        if fade > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                1.0,
                p.accent.gamma_multiply(fade),
            );
        }
        ui.painter()
            .hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.border));
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, selected, &name)
        });

        let mut open = response.double_clicked()
            || (response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        if response.clicked() {
            self.target = Some(id);
        }

        let buttons = Rect::from_min_max(
            pos2(rect.right() - 228.0, rect.top()),
            rect.max - vec2(8.0, 0.0),
        );
        let text_clip = Rect::from_min_max(rect.min, pos2(buttons.left() + 8.0, rect.bottom()));
        let painter = ui.painter_at(text_clip);
        painter.text(
            pos2(rect.left() + 12.0, rect.top() + 18.0),
            Align2::LEFT_CENTER,
            &name,
            theme::semibold(13.0),
            p.text,
        );
        painter.text(
            pos2(rect.left() + 12.0, rect.top() + 36.0),
            Align2::LEFT_CENTER,
            meta,
            theme::regular(12.0),
            p.muted,
        );

        let refused = self.hotkeys.refused().contains(&Owner::Macro(id));
        widgets::at(ui, buttons, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let more = widgets::icon_button(
                ui,
                icons::DOTS_THREE,
                self.t("Weitere Befehle", "More commands"),
            );
            egui::Popup::menu(&more).show(|ui| {
                ui.set_min_width(200.0);
                if ui.button(self.t("Öffnen", "Open")).clicked() {
                    open = true;
                }
                ui.add_enabled_ui(!self.busy(), |ui| {
                    if ui.button(self.t("Duplizieren", "Duplicate")).clicked() {
                        self.duplicate_macro(id);
                    }
                    ui.separator();
                    let delete =
                        egui::RichText::new(self.t("Makro löschen", "Delete macro")).color(p.red);
                    if ui.button(delete).clicked() {
                        self.delete_macro(id);
                    }
                });
            });
            let (icon, tip) = if running {
                (icons::STOP, self.t("Makro stoppen", "Stop macro"))
            } else {
                (icons::PLAY, self.t("Makro starten", "Run macro"))
            };
            ui.add_enabled_ui(running || !self.busy(), |ui| {
                if widgets::icon_button(ui, icon, tip).clicked() {
                    let ctx = ui.ctx().clone();
                    self.target = Some(id);
                    self.toggle(&ctx, Some(id));
                }
            });
            match &hotkey {
                Some(h) => {
                    let mut text = hotkeys::label_of(h, self.german);
                    if refused {
                        text = format!("{} {text}", icons::WARNING);
                    }
                    let cap = widgets::keycap(ui, &text);
                    if refused {
                        cap.on_hover_text(self.t(
                            "Von einem anderen Programm belegt",
                            "Taken by another program",
                        ));
                    }
                }
                None => hint(ui, self.t("Kein Hotkey", "No hotkey")),
            }
        });
        if open {
            self.set_view(View::Editor(id));
        }
    }

    // ---- editor -----------------------------------------------------------

    pub fn editor_view(&mut self, ui: &mut Ui, id: u64) {
        if self.macro_ref(id).is_none() {
            self.set_view(View::Macros);
            return;
        }
        let locked = self.busy();
        ui.add_space(16.0);
        self.editor_title(ui, id, locked);
        let count = self.macro_ref(id).map_or(0, |m| m.actions.len());
        let mut add = None;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!locked, |ui| {
                let label = format!(
                    "{} {} {}",
                    icons::PLUS,
                    self.t("Aktion", "Action"),
                    icons::CARET_DOWN
                );
                let button = ui.button(label);
                let insert = !locked
                    && ui.ctx().memory(|m| m.focused().is_none())
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Insert));
                let popup = egui::Popup::menu(&button);
                let popup = if insert {
                    popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
                } else {
                    popup
                };
                popup.show(|ui| {
                    ui.set_min_width(200.0);
                    for (label, kind) in self.new_actions() {
                        if ui.button(label).clicked() {
                            add = Some(kind);
                        }
                    }
                });
                if ui
                    .button(format!(
                        "{} {}",
                        icons::RECORD,
                        self.t("Aufnehmen", "Record")
                    ))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_recording(&ctx, Some(id));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = if self.recording().is_some() {
                    self.t("Während der Aufnahme gesperrt.", "Locked while recording.")
                        .to_owned()
                } else if locked {
                    self.t("Während des Laufs gesperrt.", "Locked while running.")
                        .to_owned()
                } else if self.editor.selection.len() > 1 {
                    let n = self.editor.selection.len();
                    format!("{n} {}", self.t("ausgewählt", "selected"))
                } else {
                    match (count, self.german) {
                        (0, _) => self.t("Keine Aktionen", "No actions").to_owned(),
                        (1, true) => "1 Aktion".to_owned(),
                        (1, false) => "1 action".to_owned(),
                        (n, true) => format!("{n} Aktionen"),
                        (n, false) => format!("{n} actions"),
                    }
                };
                hint(ui, &text);
            });
        });
        ui.separator();

        // Scrolling by hand stops following the running action.
        if self.running.is_some() && ui.input(|i| i.smooth_scroll_delta().y != 0.0) {
            self.editor.follow = false;
        }
        let mut edits = Vec::new();
        if let Some(kind) = add {
            edits.push(Edit::Add(kind));
        }
        let area = ui.available_rect_before_wrap();
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("editor", id))
            .auto_shrink(false);
        if self.recording().is_some() {
            scroll = scroll.stick_to_bottom(true);
        }
        scroll.show(ui, |ui| {
            self.macro_settings(ui, id, locked);
            ui.add_space(16.0);
            self.action_list(ui, id, locked, &mut edits);
            ui.add_space(24.0);
        });

        if self.running == Some(JobId::Macro(id)) && !self.editor.follow {
            let label = self.t("Zur aktiven Aktion", "Go to active action");
            let rect = Rect::from_center_size(
                pos2(area.center().x, area.bottom() - 22.0),
                vec2(180.0, 28.0),
            );
            if ui.put(rect, egui::Button::new(label)).clicked() {
                self.editor.follow = true;
            }
        }
        if !locked {
            self.editor_keys(ui, id, &mut edits);
            self.apply_edits(id, edits);
        }
    }

    fn editor_title(&mut self, ui: &mut Ui, id: u64, locked: bool) {
        let p = palette(ui);
        let name = self
            .macro_ref(id)
            .map_or_else(String::new, |m| m.name.clone());
        let mut delete = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if widgets::icon_button(
                ui,
                icons::CARET_LEFT,
                self.t("Makros (Alt+Links)", "Macros (Alt+Left)"),
            )
            .clicked()
            {
                self.set_view(View::Macros);
            }
            let width = ui.available_width() - 32.0;
            if ui.input(|i| i.key_pressed(Key::F2)) && !locked {
                self.editor.rename = Some(name.clone());
                self.editor.rename_focus = true;
            }
            if let Some(mut text) = self.editor.rename.take() {
                let response = ui.add_sized(
                    [width, 28.0],
                    egui::TextEdit::singleline(&mut text)
                        .char_limit(40)
                        .font(theme::semibold(16.0))
                        .align(Align2::LEFT_CENTER),
                );
                if std::mem::take(&mut self.editor.rename_focus) {
                    response.request_focus();
                }
                if response.lost_focus() {
                    let text = text.trim();
                    if !text.is_empty()
                        && !ui.input(|i| i.key_pressed(Key::Escape))
                        && let Some(m) = self.macro_mut(id)
                    {
                        m.name = text.to_owned();
                    }
                } else {
                    self.editor.rename = Some(text);
                }
            } else {
                let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
                ui.painter_at(rect).text(
                    rect.left_center() + vec2(4.0, 0.0),
                    Align2::LEFT_CENTER,
                    &name,
                    theme::semibold(16.0),
                    p.text,
                );
                if response
                    .on_hover_text(self.t("Umbenennen (F2)", "Rename (F2)"))
                    .clicked()
                    && !locked
                {
                    self.editor.rename = Some(name.clone());
                    self.editor.rename_focus = true;
                }
            }
            let more = widgets::icon_button(
                ui,
                icons::DOTS_THREE,
                self.t("Weitere Befehle", "More commands"),
            );
            egui::Popup::menu(&more).show(|ui| {
                ui.set_min_width(200.0);
                ui.add_enabled_ui(!locked, |ui| {
                    if ui.button(self.t("Umbenennen", "Rename")).clicked() {
                        self.editor.rename = Some(name.clone());
                        self.editor.rename_focus = true;
                    }
                    if ui.button(self.t("Duplizieren", "Duplicate")).clicked() {
                        self.duplicate_macro(id);
                    }
                    ui.separator();
                    let text =
                        egui::RichText::new(self.t("Makro löschen", "Delete macro")).color(p.red);
                    delete = ui.button(text).clicked();
                });
            });
        });
        if delete {
            self.delete_macro(id);
        }
    }

    fn macro_settings(&mut self, ui: &mut Ui, id: u64, locked: bool) {
        ui.add_enabled_ui(!locked, |ui| {
            let hotkey = self
                .macro_ref(id)
                .and_then(|m| m.hotkey.as_deref())
                .and_then(hotkeys::parse)
                .unwrap_or_default();
            let field = KeyField::Hotkey(Owner::Macro(id));
            form_row(ui, self.t("Hotkey", "Hotkey"), |ui| {
                let placeholder = self.t("Hotkey festlegen", "Set hotkey");
                if self.key_field(ui, field, hotkey, placeholder, true)
                    && let Some(m) = self.macro_mut(id)
                {
                    m.hotkey = None;
                    self.note = None;
                }
            });
            self.field_note_for(ui, field);

            let german = self.german;
            let Some(m) = self.macro_mut(id) else { return };
            let t = |de: &'static str, en: &'static str| if german { de } else { en };
            form_row(ui, t("Wiederholungen", "Repetitions"), |ui| {
                let mut endless = m.repeat == 0;
                ui.add_enabled_ui(!endless, |ui| {
                    let mut repeat = u64::from(m.repeat.max(1));
                    if widgets::number_u64(ui, "repeat", &mut repeat, 1, 100_000, 72.0) && !endless
                    {
                        m.repeat = repeat as u32;
                    }
                });
                if ui.checkbox(&mut endless, t("Endlos", "Endless")).changed() {
                    m.repeat = u32::from(!endless);
                }
            });
            form_row(ui, t("Tempo", "Speed"), |ui| {
                let mut percent = (m.speed * 100.0).round() as u64;
                if widgets::number_u64(ui, "speed", &mut percent, 10, 1000, 72.0) {
                    m.speed = percent as f32 / 100.0;
                }
                ui.label("%");
            });
        });
    }

    fn new_actions(&self) -> [(String, ActionKind); 6] {
        let label = |icon, de, en| format!("{icon}  {}", self.t(de, en));
        [
            (
                label(icons::CURSOR_CLICK, "Mausklick", "Mouse click"),
                ActionKind::Click {
                    button: MouseButton::Left,
                    mode: PressMode::Click,
                    pos: None,
                },
            ),
            (
                label(icons::ARROWS_OUT_CARDINAL, "Mausbewegung", "Mouse move"),
                ActionKind::Move {
                    to: Point { x: 0, y: 0 },
                    duration_ms: 0,
                },
            ),
            (
                label(icons::MOUSE_SCROLL, "Scrollen", "Scroll"),
                ActionKind::Scroll {
                    vertical: -3,
                    horizontal: 0,
                },
            ),
            (
                label(icons::KEYBOARD, "Taste", "Key"),
                ActionKind::Key {
                    key: KeyStroke::default(),
                    mode: PressMode::Click,
                },
            ),
            (
                label(icons::TEXT_T, "Text eingeben", "Type text"),
                ActionKind::Text {
                    text: String::new(),
                },
            ),
            (
                label(icons::TIMER, "Warten", "Wait"),
                ActionKind::Wait {
                    ms: 500,
                    jitter_ms: 0,
                },
            ),
        ]
    }

    fn action_list(&mut self, ui: &mut Ui, id: u64, locked: bool, edits: &mut Vec<Edit>) {
        let Some(m) = self.macro_ref(id) else { return };
        if m.actions.is_empty() {
            let title = self.t("Dieses Makro ist leer", "This macro is empty");
            let body = self.t(
                "Füge eine Aktion hinzu oder nimm deine Eingaben auf.",
                "Add an action or record your input.",
            );
            empty_state(ui, icons::CURSOR_CLICK, title, body, |_| {});
            return;
        }
        let list = rows(&m.actions, &self.editor);
        let status = self.status();
        let active = (self.running == Some(JobId::Macro(id)))
            .then_some(status.action)
            .flatten();
        let mut rects = Vec::with_capacity(list.len());

        ui.spacing_mut().item_spacing.y = 0.0;
        for row in &list {
            let rect = self.action_row(ui, id, *row, locked, active, &status, edits);
            rects.push((*row, rect));
            if self.editor.expanded == Some(row.start) && !row.group && !locked {
                self.action_params(ui, id, row.start);
            }
        }

        // Dragging: show the insertion line, move on release.
        let Some((from, len)) = self.editor.drag else {
            return;
        };
        let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) else {
            self.editor.drag = None;
            return;
        };
        let below = rects.iter().find(|(_, r)| r.center().y > pointer.y);
        let to = below.map_or_else(
            || rects.last().map_or(0, |(row, _)| row.start + row.len),
            |(row, _)| row.start,
        );
        let y = below.map_or_else(
            || rects.last().map_or(0.0, |(_, r)| r.bottom()),
            |(_, r)| r.top(),
        );
        if let Some((_, first)) = rects.first() {
            ui.painter()
                .hline(first.x_range(), y, Stroke::new(2.0, palette(ui).accent));
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if ui.input(|i| i.pointer.any_released()) {
            edits.push(Edit::Move { from, len, to });
            self.editor.drag = None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn action_row(
        &mut self,
        ui: &mut Ui,
        id: u64,
        row: Row,
        locked: bool,
        active: Option<usize>,
        status: &crate::engine::Status,
        edits: &mut Vec<Edit>,
    ) -> Rect {
        let p = palette(ui);
        let Some(m) = self.macro_ref(id) else {
            return Rect::NOTHING;
        };
        let items = &m.actions[row.start..row.start + row.len];
        let enabled = items.iter().any(|a| a.enabled);
        let waiting = matches!(items[0].kind, ActionKind::Wait { .. });
        let (mut icon, mut title, mut value) = self.describe(&items[0]);
        if row.group {
            let total: u64 = items
                .iter()
                .map(|a| match a.kind {
                    ActionKind::Move { duration_ms, .. } => duration_ms,
                    _ => 0,
                })
                .sum();
            title = self.t("Mausbewegung", "Mouse move").to_owned();
            value = format!(
                "{} {}, {}",
                row.len,
                self.t("Punkte", "points"),
                duration(total, self.german)
            );
        }
        let problem = items
            .iter()
            .find_map(|a| self.action_problem(a))
            .filter(|_| enabled);
        if let Some(problem) = problem {
            icon = icons::WARNING_CIRCLE;
            value = problem.to_owned();
        }

        let height = if waiting { 26.0 } else { 36.0 };
        let sense = if locked {
            Sense::hover()
        } else {
            Sense::click()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), sense);
        let running = active.is_some_and(|a| (row.start..row.start + row.len).contains(&a));
        let selected = self.editor.selection.contains(row.start);
        // Commands on a marked row act on everything that is marked.
        let many = selected && self.editor.selection.len() > row.len;
        let targets: Vec<usize> = if many {
            self.editor.selection.items()
        } else {
            (row.start..row.start + row.len).collect()
        };
        let hovered = ui.rect_contains_pointer(rect);

        if running
            && self.editor.follow
            && !ui.clip_rect().shrink(height * 2.0).contains(rect.center())
        {
            response.scroll_to_me(Some(Align::Center));
        }
        if self.editor.scroll_to == Some(row.start) {
            response.scroll_to_me(Some(Align::Center));
            self.editor.scroll_to = None;
        }
        // Rows outside the view need no painting.
        if !ui.is_rect_visible(rect) {
            return rect;
        }

        let fade = ui.ctx().animate_bool_with_time_and_easing(
            egui::Id::unique(("running", id, row.start)),
            running,
            widgets::anim(ui, 0.15),
            egui::emath::easing::cubic_out,
        );
        let base = if selected {
            p.surface_3
        } else if hovered && !locked {
            p.surface_2
        } else {
            p.bg
        };
        let mut fill = theme::mix(base, p.accent_tint, fade);
        if let Some((start, count, since)) = self.editor.flash
            && (start..start + count).contains(&row.start)
        {
            let t = since.elapsed().as_secs_f32() / 0.6;
            if t < 1.0 && widgets::anim(ui, 1.0) > 0.0 {
                fill = theme::mix(p.accent_tint, fill, egui::emath::easing::cubic_out(t));
                ui.ctx().request_repaint();
            }
        }
        widgets::fill_row(ui, rect, fill);
        if fade > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, vec2(3.0, height)),
                1.0,
                p.accent.gamma_multiply(fade),
            );
        }

        let color = if !enabled {
            p.disabled
        } else if waiting && !running {
            p.muted
        } else {
            p.text
        };
        let y = rect.center().y;
        let mut x = rect.left() + 6.0;

        // Checkbox, drag handle, number, icon, title.
        let mut on = enabled;
        let check = Rect::from_min_size(pos2(x, y - 12.0), vec2(24.0, 24.0));
        widgets::at(ui, check, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().interact_size.y = 20.0;
            if locked {
                ui.disable();
            }
            if ui.checkbox(&mut on, "").changed() {
                edits.push(Edit::Enable(targets.clone(), on));
            }
        });
        x += 28.0;
        let handle = Rect::from_min_size(pos2(x, rect.top()), vec2(20.0, height));
        ui.painter().text(
            handle.center(),
            Align2::CENTER_CENTER,
            icons::DOTS_SIX_VERTICAL,
            theme::regular(14.0),
            p.muted,
        );
        if !locked {
            let drag = ui
                .interact(
                    handle,
                    egui::Id::unique(("drag", id, row.start)),
                    Sense::drag(),
                )
                .on_hover_cursor(egui::CursorIcon::Grab);
            if drag.drag_started() {
                // A marked block moves as a whole.
                self.editor.drag = match self.editor.selection.block().filter(|_| many) {
                    Some(block) => Some(block),
                    None => {
                        self.editor.selection.set(row.start, row.len);
                        Some((row.start, row.len))
                    }
                };
            }
        }
        x += 24.0;
        ui.painter().text(
            pos2(x + 26.0, y),
            Align2::RIGHT_CENTER,
            (row.start + 1).to_string(),
            theme::mono(12.0),
            p.muted,
        );
        x += 34.0;
        let is_group_head = !row.group && self.editor.open_groups.contains(&row.start);
        if row.group || is_group_head {
            let caret = Rect::from_min_size(pos2(x - 4.0, rect.top()), vec2(22.0, height));
            let glyph = if row.group {
                icons::CARET_RIGHT
            } else {
                icons::CARET_DOWN
            };
            ui.painter().text(
                caret.center(),
                Align2::CENTER_CENTER,
                glyph,
                theme::regular(14.0),
                color,
            );
            let tip = self.t("Einzelne Bewegungen zeigen", "Show single moves");
            if ui
                .interact(
                    caret,
                    egui::Id::unique(("group", id, row.start)),
                    Sense::click(),
                )
                .on_hover_text(tip)
                .clicked()
                && !self.editor.open_groups.remove(&row.start)
            {
                self.editor.open_groups.insert(row.start);
            }
        } else {
            let tint = if problem.is_some() { p.red } else { color };
            ui.painter().text(
                pos2(x + 8.0, y),
                Align2::CENTER_CENTER,
                icon,
                theme::regular(16.0),
                tint,
            );
        }
        x += 24.0;

        let show_buttons = !locked && (hovered || (selected && !many));
        let mut right = rect.right() - 8.0;
        if show_buttons {
            let buttons = Rect::from_min_max(pos2(right - 60.0, y - 14.0), pos2(right, y + 14.0));
            widgets::at(ui, buttons, Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if widgets::icon_button(ui, icons::TRASH, self.t("Löschen (Entf)", "Delete (Del)"))
                    .clicked()
                {
                    edits.push(Edit::Delete(targets.clone()));
                }
                if widgets::icon_button(
                    ui,
                    icons::COPY,
                    self.t("Duplizieren (Strg+D)", "Duplicate (Ctrl+D)"),
                )
                .clicked()
                {
                    edits.push(Edit::Duplicate(targets.clone()));
                }
            });
            right -= 68.0;
        }

        let title_font = if running {
            theme::semibold(13.0)
        } else {
            theme::regular(13.0)
        };
        let title_rect =
            ui.painter()
                .text(pos2(x, y), Align2::LEFT_CENTER, &title, title_font, color);
        let value_color = if problem.is_some() { p.red } else { color };
        let value_clip = Rect::from_min_max(
            pos2(title_rect.right() + 8.0, rect.top()),
            pos2(right, rect.bottom()),
        );
        let value_rect = ui.painter_at(value_clip).text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            &value,
            theme::mono(12.0),
            value_color,
        );

        // Live progress of waits and mouse moves.
        if running
            && !status.action_duration.is_zero()
            && let Some(since) = status.action_started
        {
            let share = (status.now().saturating_duration_since(since).as_secs_f32()
                / status.action_duration.as_secs_f32())
            .min(1.0);
            let from = title_rect.right() + 12.0;
            let to = (value_rect.left() - 12.0).max(from);
            let line = Rect::from_min_max(pos2(from, y - 1.0), pos2(to, y + 1.0));
            ui.painter().rect_filled(line, 1.0, p.border);
            let mut done = line;
            done.set_width(line.width() * share);
            ui.painter().rect_filled(done, 1.0, p.accent);
        }

        if response.clicked() {
            let modifiers = ui.input(|i| i.modifiers);
            if modifiers.shift {
                self.editor.selection.extend(row.start, row.len);
                self.editor.expanded = None;
            } else if modifiers.command {
                self.editor.selection.toggle(row.start, row.len);
                self.editor.expanded = None;
            } else if self.editor.selection.is_only(row.start, row.len) && !row.group {
                self.editor.expanded = if self.editor.expanded == Some(row.start) {
                    None
                } else {
                    Some(row.start)
                };
            } else {
                self.editor.selection.set(row.start, row.len);
                self.editor.expanded = None;
            }
        }
        // A right click on an unmarked row moves the selection there.
        if !locked && response.secondary_clicked() && !selected {
            self.editor.selection.set(row.start, row.len);
            self.editor.expanded = None;
        }
        if !locked {
            let len = self.macro_ref(id).map_or(0, |m| m.actions.len());
            response.context_menu(|ui| {
                ui.set_min_width(180.0);
                if ui.button(self.t("Duplizieren", "Duplicate")).clicked() {
                    edits.push(Edit::Duplicate(targets.clone()));
                }
                let toggle = if enabled {
                    self.t("Deaktivieren", "Disable")
                } else {
                    self.t("Aktivieren", "Enable")
                };
                if ui.button(toggle).clicked() {
                    edits.push(Edit::Enable(targets.clone(), !enabled));
                }
                // A marked block moves as a whole, like with Alt+arrows.
                let (from, size) = self
                    .editor
                    .selection
                    .block()
                    .filter(|_| many)
                    .unwrap_or((row.start, row.len));
                let up = egui::Button::new(self.t("Nach oben", "Move up"));
                if ui.add_enabled(from > 0, up).clicked() {
                    edits.push(Edit::Move {
                        from,
                        len: size,
                        to: from - 1,
                    });
                }
                let down = egui::Button::new(self.t("Nach unten", "Move down"));
                if ui.add_enabled(from + size < len, down).clicked() {
                    edits.push(Edit::Move {
                        from,
                        len: size,
                        to: from + size + 1,
                    });
                }
                if ui.button(self.t("Löschen", "Delete")).clicked() {
                    edits.push(Edit::Delete(targets.clone()));
                }
            });
        }
        rect
    }

    fn action_params(&mut self, ui: &mut Ui, id: u64, index: usize) {
        let Some(original) = self
            .macro_ref(id)
            .and_then(|m| m.actions.get(index))
            .map(|a| a.kind.clone())
        else {
            return;
        };
        let mut kind = original.clone();
        let mut pick = false;
        ui.horizontal(|ui| {
            ui.add_space(58.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.add_space(6.0);
                match &mut kind {
                    ActionKind::Click { button, mode, pos } => {
                        self.param_click(ui, button, mode, pos, &mut pick);
                    }
                    ActionKind::Key { key, mode } => {
                        let field = KeyField::Action(id, index);
                        form_row_width(ui, PARAM_LABEL, self.t("Taste", "Key"), |ui| {
                            let placeholder = self.t("Taste wählen …", "Choose a key …");
                            if self.key_field(ui, field, *key, placeholder, true) {
                                *key = KeyStroke::default();
                            }
                        });
                        let labels = [
                            self.t("Tippen", "Tap"),
                            self.t("Doppelt tippen", "Double tap"),
                            self.t("Drücken", "Press"),
                            self.t("Loslassen", "Release"),
                        ];
                        mode_row(ui, self.t("Art", "Mode"), &labels, mode);
                    }
                    ActionKind::Wait { ms, jitter_ms } => {
                        form_row_width(ui, PARAM_LABEL, self.t("Dauer", "Duration"), |ui| {
                            time_field(ui, "wait", ms, 1, 86_400_000);
                        });
                        form_row_width(ui, PARAM_LABEL, self.t("Zufall ±", "Random ±"), |ui| {
                            widgets::number_u64(ui, "wait_jitter", jitter_ms, 0, 86_400_000, 72.0);
                            ui.label("ms");
                        });
                    }
                    ActionKind::Move { to, duration_ms } => {
                        form_row_width(ui, PARAM_LABEL, self.t("Ziel", "Target"), |ui| {
                            point_fields(ui, to);
                        });
                        form_row_width(ui, PARAM_LABEL, "", |ui| {
                            pick = ui
                                .button(format!(
                                    "{} {}",
                                    icons::CROSSHAIR_SIMPLE,
                                    self.t("Wählen", "Pick")
                                ))
                                .clicked();
                        });
                        form_row_width(ui, PARAM_LABEL, self.t("Dauer", "Duration"), |ui| {
                            widgets::number_u64(ui, "move_time", duration_ms, 0, 60_000, 72.0);
                            ui.label("ms");
                        });
                    }
                    ActionKind::Scroll {
                        vertical,
                        horizontal,
                    } => {
                        let mut direction = match (*vertical, *horizontal) {
                            (v, h) if v.abs() >= h.abs() && v > 0 => 0,
                            (v, h) if v.abs() >= h.abs() => 1,
                            (_, h) if h < 0 => 2,
                            _ => 3,
                        };
                        let mut notches =
                            u64::from(vertical.unsigned_abs().max(horizontal.unsigned_abs()))
                                .max(1);
                        let labels = [
                            self.t("Hoch", "Up"),
                            self.t("Runter", "Down"),
                            self.t("Links", "Left"),
                            self.t("Rechts", "Right"),
                        ];
                        let mut changed = false;
                        form_row_width(ui, PARAM_LABEL, self.t("Richtung", "Direction"), |ui| {
                            changed |=
                                widgets::dropdown(ui, "direction", 160.0, &labels, &mut direction);
                        });
                        form_row_width(ui, PARAM_LABEL, self.t("Rasten", "Notches"), |ui| {
                            changed |=
                                widgets::number_u64(ui, "notches", &mut notches, 1, 100, 72.0);
                        });
                        if changed {
                            let n = notches as i32;
                            (*vertical, *horizontal) =
                                [(n, 0), (-n, 0), (0, -n), (0, n)][direction];
                        }
                    }
                    ActionKind::Text { text } => {
                        form_row_width(ui, PARAM_LABEL, self.t("Text", "Text"), |ui| {
                            ui.add(
                                egui::TextEdit::multiline(text)
                                    .desired_rows(3)
                                    .desired_width(ui.available_width())
                                    .char_limit(10_000),
                            );
                        });
                    }
                }
                ui.add_space(8.0);
            });
        });
        // A key capture writes to the settings itself, so only store real edits.
        if kind != original
            && let Some(a) = self.macro_mut(id).and_then(|m| m.actions.get_mut(index))
        {
            a.kind = kind;
        }
        if pick {
            let ctx = ui.ctx().clone();
            self.start_pick(&ctx, PickTarget::Action(id, index));
        }
    }

    fn param_click(
        &mut self,
        ui: &mut Ui,
        button: &mut MouseButton,
        mode: &mut PressMode,
        pos: &mut Option<Point>,
        pick: &mut bool,
    ) {
        const BUTTONS: [MouseButton; 5] = [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::X1,
            MouseButton::X2,
        ];
        let mut selected = BUTTONS.iter().position(|b| b == button).unwrap_or(0);
        form_row_width(ui, PARAM_LABEL, self.t("Maustaste", "Button"), |ui| {
            if widgets::dropdown(
                ui,
                "param_button",
                200.0,
                &self.button_labels(),
                &mut selected,
            ) {
                *button = BUTTONS[selected];
            }
        });
        let labels = [
            self.t("Einfach", "Single"),
            self.t("Doppelt", "Double"),
            self.t("Drücken", "Press"),
            self.t("Loslassen", "Release"),
        ];
        mode_row(ui, self.t("Art", "Mode"), &labels, mode);
        let mut fixed = usize::from(pos.is_some());
        form_row_width(ui, PARAM_LABEL, self.t("Ort", "Where"), |ui| {
            let labels = [
                self.t("Mauszeiger", "Pointer"),
                self.t("Feste Position", "Fixed position"),
            ];
            if segmented(ui, "param_where", &labels, &mut fixed) {
                *pos = (fixed == 1).then(input::cursor_pos);
            }
        });
        if let Some(point) = pos {
            form_row_width(ui, PARAM_LABEL, "", |ui| point_fields(ui, point));
            form_row_width(ui, PARAM_LABEL, "", |ui| {
                *pick = ui
                    .button(format!(
                        "{} {}",
                        icons::CROSSHAIR_SIMPLE,
                        self.t("Wählen", "Pick")
                    ))
                    .clicked();
            });
        }
    }

    fn editor_keys(&mut self, ui: &mut Ui, id: u64, edits: &mut Vec<Edit>) {
        if ui.ctx().memory(|m| m.focused().is_some()) || egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let Some(m) = self.macro_ref(id) else { return };
        let count = m.actions.len();
        let list = rows(&m.actions, &self.editor);
        let cursor = self.editor.selection.cursor();
        let current = cursor.and_then(|c| list.iter().position(|r| r.start == c));
        let key = |mods, key| ui.input_mut(|i| i.consume_key(mods, key));

        if key(Modifiers::CTRL, Key::Z)
            && let Some(actions) = self.editor.history.pop()
        {
            self.apply_undo(Undo::Actions(id, actions));
            return;
        }
        if key(Modifiers::CTRL, Key::A) {
            self.editor.selection.all(count);
            self.editor.expanded = None;
            return;
        }
        let Some(index) = current else {
            if (key(Modifiers::NONE, Key::ArrowDown) || key(Modifiers::NONE, Key::ArrowUp))
                && let Some(first) = list.first()
            {
                self.editor.selection.set(first.start, first.len);
            }
            return;
        };
        let row = list[index];
        // A block with gaps cannot be moved, so only the current row is.
        let (from, len) = self
            .editor
            .selection
            .block()
            .unwrap_or((row.start, row.len));
        let above = list.iter().rev().find(|r| r.start < from);
        let below = list.iter().find(|r| r.start >= from + len);
        let marked = self.editor.selection.items();
        // Modified arrows come first: a plain match also accepts extra Shift or Alt.
        if key(Modifiers::ALT, Key::ArrowUp) {
            if let Some(above) = above {
                edits.push(Edit::Move {
                    from,
                    len,
                    to: above.start,
                });
            }
        } else if key(Modifiers::ALT, Key::ArrowDown) {
            if let Some(below) = below {
                edits.push(Edit::Move {
                    from,
                    len,
                    to: below.start + below.len,
                });
            }
        } else if key(Modifiers::SHIFT, Key::ArrowUp) && index > 0 {
            let next = list[index - 1];
            self.editor.selection.extend(next.start, next.len);
            self.editor.expanded = None;
            self.editor.scroll_to = Some(next.start);
        } else if key(Modifiers::SHIFT, Key::ArrowDown) && index + 1 < list.len() {
            let next = list[index + 1];
            self.editor.selection.extend(next.start, next.len);
            self.editor.expanded = None;
            self.editor.scroll_to = Some(next.start);
        } else if key(Modifiers::NONE, Key::ArrowUp) && index > 0 {
            let next = list[index - 1];
            self.editor.selection.set(next.start, next.len);
            self.editor.scroll_to = Some(next.start);
        } else if key(Modifiers::NONE, Key::ArrowDown) && index + 1 < list.len() {
            let next = list[index + 1];
            self.editor.selection.set(next.start, next.len);
            self.editor.scroll_to = Some(next.start);
        } else if key(Modifiers::NONE, Key::Delete) {
            edits.push(Edit::Delete(marked));
        } else if key(Modifiers::CTRL, Key::D) {
            edits.push(Edit::Duplicate(marked));
        } else if key(Modifiers::NONE, Key::Enter) && !row.group && marked.len() == 1 {
            self.editor.expanded = Some(row.start);
        } else if key(Modifiers::NONE, Key::Space)
            && let Some(m) = self.macro_ref(id)
        {
            let on = !m.actions[row.start].enabled;
            edits.push(Edit::Enable(marked, on));
        }
    }

    fn apply_edits(&mut self, id: u64, edits: Vec<Edit>) {
        for edit in edits {
            self.remember(id);
            let behind = self.editor.selection.items().last().copied();
            let german = self.german;
            let Some(m) = self.settings.macros.iter_mut().find(|m| m.id == id) else {
                return;
            };
            let in_range = |start: usize, len: usize| start + len <= m.actions.len();
            match edit {
                Edit::Enable(items, on) => {
                    for i in items {
                        if let Some(a) = m.actions.get_mut(i) {
                            a.enabled = on;
                        }
                    }
                }
                Edit::Delete(items) if !items.is_empty() => {
                    let old = m.actions.clone();
                    let first = items[0];
                    selection::remove(&mut m.actions, &items);
                    let n = old.len() - m.actions.len();
                    if m.actions.is_empty() {
                        self.editor.selection.clear();
                    } else {
                        self.editor.selection.set(first.min(m.actions.len() - 1), 1);
                    }
                    self.editor.expanded = None;
                    self.editor.open_groups.clear();
                    let text = match (n, german) {
                        (1, true) => "Aktion gelöscht".to_owned(),
                        (1, false) => "Action deleted".to_owned(),
                        (n, true) => format!("{n} Aktionen gelöscht"),
                        (n, false) => format!("{n} actions deleted"),
                    };
                    self.show_toast(text, Some(Undo::Actions(id, old)));
                }
                Edit::Duplicate(items) if !items.is_empty() => {
                    let before = m.actions.len();
                    let at = selection::duplicate(&mut m.actions, &items);
                    let n = m.actions.len() - before;
                    self.editor.selection.set(at, n);
                    self.editor.expanded = None;
                    self.editor.open_groups.clear();
                    self.editor.flash = Some((at, n, Instant::now()));
                }
                Edit::Move { from, len, to } if in_range(from, len) && to <= m.actions.len() => {
                    let new = move_block(&mut m.actions, from, len, to);
                    self.editor.selection.set(new, len);
                    self.editor.expanded = None;
                    self.editor.open_groups.clear();
                }
                Edit::Add(mut kind) => {
                    if let ActionKind::Move { to, .. } = &mut kind {
                        *to = input::cursor_pos();
                    }
                    let at = behind.map_or(m.actions.len(), |s| (s + 1).min(m.actions.len()));
                    m.actions.insert(at, Action::new(kind));
                    self.editor.selection.set(at, 1);
                    self.editor.expanded = Some(at);
                    self.editor.scroll_to = Some(at);
                    self.editor.flash = Some((at, 1, Instant::now()));
                }
                _ => {}
            }
        }
    }
}

fn point_fields(ui: &mut Ui, point: &mut Point) {
    ui.label("X");
    widgets::number_i32(ui, "point_x", &mut point.x, 64.0);
    ui.label("Y");
    widgets::number_i32(ui, "point_y", &mut point.y, 64.0);
}

fn mode_row(ui: &mut Ui, label: &str, labels: &[&str; 4], mode: &mut PressMode) {
    const MODES: [PressMode; 4] = [
        PressMode::Click,
        PressMode::Double,
        PressMode::Down,
        PressMode::Up,
    ];
    let mut selected = MODES.iter().position(|m| m == mode).unwrap_or(0);
    form_row_width(ui, PARAM_LABEL, label, |ui| {
        if widgets::dropdown(ui, "mode", 200.0, labels, &mut selected) {
            *mode = MODES[selected];
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(ms: u64) -> Action {
        Action::new(ActionKind::Wait { ms, jitter_ms: 0 })
    }
    fn mv() -> Action {
        Action::new(ActionKind::Move {
            to: Point { x: 0, y: 0 },
            duration_ms: 1,
        })
    }
    fn times(actions: &[Action]) -> Vec<u64> {
        actions
            .iter()
            .map(|a| match a.kind {
                ActionKind::Wait { ms, .. } => ms,
                _ => 0,
            })
            .collect()
    }

    #[test]
    fn moves_blocks_in_both_directions() {
        let mut a: Vec<Action> = (1..=5).map(wait).collect();
        assert_eq!(move_block(&mut a, 0, 2, 4), 2);
        assert_eq!(times(&a), [3, 4, 1, 2, 5]);
        assert_eq!(move_block(&mut a, 2, 2, 0), 0);
        assert_eq!(times(&a), [1, 2, 3, 4, 5]);
        assert_eq!(move_block(&mut a, 1, 2, 2), 1);
        assert_eq!(times(&a), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn groups_runs_of_mouse_moves() {
        let actions = [wait(1), mv(), mv(), mv(), wait(2), mv()];
        let mut editor = Editor::default();
        let shape = |e: &Editor| {
            rows(&actions, e)
                .iter()
                .map(|r| (r.start, r.len, r.group))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shape(&editor),
            [(0, 1, false), (1, 3, true), (4, 1, false), (5, 1, false)]
        );
        editor.open_groups.insert(1);
        assert_eq!(shape(&editor).len(), 6);
    }
}
