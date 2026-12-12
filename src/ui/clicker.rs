//! The clicker view: profile, input, interval, positions, start and end.

use eframe::egui::{self, Align, Align2, Id, Key, Layout, Modifiers, Sense, Stroke, Ui, vec2};
use egui_phosphor::regular as icons;

use super::app::{App, KeyField, PickTarget, Undo};
use super::selection;
use super::shell::duration;
use super::theme::{self, palette};
use super::widgets::{self, form_row, hint, segmented};
use crate::engine::JobId;
use crate::hotkeys::{self, Owner};
use crate::model::{
    ClickerConfig, DEFAULT_PRESS_MS, KeyStroke, Limit, MouseButton, Profile, Target,
};
use crate::win::system;

const BUTTONS: [MouseButton; 5] = [
    MouseButton::Left,
    MouseButton::Right,
    MouseButton::Middle,
    MouseButton::X1,
    MouseButton::X2,
];
const DAY_MS: u64 = 86_400_000;

impl App {
    pub fn button_labels(&self) -> [&'static str; 5] {
        [
            self.t("Links", "Left"),
            self.t("Rechts", "Right"),
            self.t("Mitte", "Middle"),
            self.t("Seitentaste 1 (Zurück)", "Side button 1 (Back)"),
            self.t("Seitentaste 2 (Vor)", "Side button 2 (Forward)"),
        ]
    }

    pub fn clicker_view(&mut self, ui: &mut Ui) {
        let output = egui::ScrollArea::vertical()
            .id_salt("clicker")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(720.0));
                ui.add_space(8.0);
                let locked = self.busy();
                let label = self.t("Expertenmodus", "Expert mode");
                if widgets::switch(ui, &mut self.settings.clicker_expert, label) {
                    self.marked_positions.clear();
                }
                let expert = self.settings.clicker_expert;
                if expert {
                    ui.add_space(8.0);
                    self.profile_row(ui, locked);
                } else {
                    self.simple_profile_row(ui, locked);
                }
                let index = self.settings.active_profile;
                let mut c = self.settings.profiles[index].clicker.clone();
                let before = c.clone();

                if expert {
                    self.expert_form(ui, &mut c, locked);
                } else {
                    self.simple_form(ui, &mut c, locked);
                }

                // A key capture or undo may have changed the profile meanwhile.
                if c != before && self.settings.profiles[index].clicker == before {
                    self.settings.profiles[index].clicker = c;
                }
            });
        if !self.settings.clicker_expert {
            self.overflow = Some(output.content_size.y - output.inner_rect.height());
        }
    }

    fn lock_reason(&self) -> &'static str {
        if self.recording().is_some() {
            self.t("Während der Aufnahme gesperrt.", "Locked while recording.")
        } else {
            self.t("Während des Laufs gesperrt.", "Locked while running.")
        }
    }

    fn expert_form(&mut self, ui: &mut Ui, c: &mut ClickerConfig, locked: bool) {
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(self.t("Aktion", "Action")).font(theme::semibold(13.0)));
            if locked {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    hint(ui, self.lock_reason());
                });
            }
        });
        ui.add_enabled_ui(!locked, |ui| {
            self.input_section(ui, c);
            widgets::section(ui, self.t("Intervall", "Interval"));
            self.interval_row(ui, c);
            self.jitter_row(ui, c);
        });
        self.position_section(ui, c, locked);
        ui.add_enabled_ui(!locked, |ui| self.limit_section(ui, c));
        ui.add_space(24.0);
    }

    /// Only what is needed for everyday use. Options that are set but not shown
    /// are listed, so nothing acts unseen.
    fn simple_form(&mut self, ui: &mut Ui, c: &mut ClickerConfig, locked: bool) {
        if locked {
            hint(ui, self.lock_reason());
        }
        ui.add_enabled_ui(!locked, |ui| {
            self.target_rows(ui, c);
            self.interval_row(ui, c);
            self.hotkey_mode_row(ui);
            self.place_row(ui, c);
        });
        if c.use_positions {
            self.simple_positions(ui, c, locked);
        }
        let extras = extras(c, self.german);
        if !extras.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let text = format!(
                    "{} {}",
                    self.t("Auch aktiv:", "Also active:"),
                    extras.join(" · ")
                );
                hint(ui, &text);
                let link = egui::RichText::new(self.t("Ändern", "Change")).small();
                if ui.link(link).clicked() {
                    self.settings.clicker_expert = true;
                }
            });
        }
        ui.add_space(12.0);
    }

    /// Choosing between profiles; managing them is left to expert mode.
    fn simple_profile_row(&mut self, ui: &mut Ui, locked: bool) {
        if self.settings.profiles.len() < 2 {
            return;
        }
        let names: Vec<String> = self
            .settings
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut selected = self.settings.active_profile;
        ui.add_enabled_ui(!locked, |ui| {
            form_row(ui, self.t("Profil", "Profile"), |ui| {
                if widgets::dropdown(ui, "profile", 216.0, &names, &mut selected) {
                    self.settings.active_profile = selected;
                    self.note = None;
                }
            });
        });
    }

    /// One line per position: pick it again or remove it.
    fn simple_positions(&mut self, ui: &mut Ui, c: &mut ClickerConfig, locked: bool) {
        let p = palette(ui);
        let status = self.status();
        let active =
            (self.running == Some(JobId::Clicker) && status.clicks > 0).then_some(status.position);
        let mut remove = None;
        let mut pick = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, point) in c.positions.iter().enumerate() {
                let row = ui.available_rect_before_wrap();
                let row = egui::Rect::from_min_size(row.min, vec2(row.width(), 28.0));
                if active == Some(i) {
                    widgets::fill_row(ui, row, p.accent_tint);
                }
                ui.allocate_ui_with_layout(
                    row.size(),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add_space(8.0);
                        let outside = !system::on_screen(*point);
                        let mut text = format!("{}.   {} · {}", i + 1, point.x, point.y);
                        if outside {
                            text = format!("{text}   {}", icons::WARNING);
                        }
                        let color = if outside { p.amber } else { p.text };
                        let label = ui.label(
                            egui::RichText::new(text)
                                .font(theme::mono(12.0))
                                .color(color),
                        );
                        if outside {
                            label.on_hover_text(
                                self.t(
                                    "Liegt außerhalb aller Bildschirme.",
                                    "Outside all screens.",
                                ),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(!locked, |ui| {
                                if widgets::icon_button(
                                    ui,
                                    icons::X,
                                    self.t("Position entfernen", "Remove position"),
                                )
                                .clicked()
                                {
                                    remove = Some(i);
                                }
                                if widgets::icon_button(
                                    ui,
                                    icons::CROSSHAIR_SIMPLE,
                                    self.t("Neu wählen", "Pick again"),
                                )
                                .clicked()
                                {
                                    pick = Some(PickTarget::Position(i));
                                }
                            });
                        });
                    },
                );
            }
        });
        ui.add_enabled_ui(!locked, |ui| {
            let label = format!(
                "{} {}",
                icons::CROSSHAIR_SIMPLE,
                self.t("Position wählen", "Pick position")
            );
            if ui.button(label).clicked() {
                pick = Some(PickTarget::NewPosition);
            }
        });
        if let Some(i) = remove {
            self.remove_position(c, i);
        }
        if let Some(target) = pick {
            self.pick_for(ui, c, target);
        }
    }

    fn remove_position(&mut self, c: &mut ClickerConfig, i: usize) {
        self.marked_positions.clear();
        let point = c.positions.remove(i);
        let text = self.t("Position entfernt", "Position removed");
        self.show_toast(
            text.into(),
            Some(Undo::Position(self.settings.active_profile, i, point)),
        );
    }

    fn pick_for(&mut self, ui: &Ui, c: &ClickerConfig, target: PickTarget) {
        // Store pending edits first; picking writes to the settings directly.
        let index = self.settings.active_profile;
        self.settings.profiles[index].clicker = c.clone();
        let ctx = ui.ctx().clone();
        self.start_pick(&ctx, target);
    }

    fn profile_row(&mut self, ui: &mut Ui, locked: bool) {
        let active = self.settings.active_profile;
        ui.add_enabled_ui(!locked, |ui| {
            form_row(ui, self.t("Profil", "Profile"), |ui| {
                let width = (ui.available_width() - 36.0).min(240.0);
                if let Some(mut name) = self.profile_rename.take() {
                    let response = ui.add_sized(
                        [width, 28.0],
                        egui::TextEdit::singleline(&mut name)
                            .char_limit(40)
                            .align(Align2::LEFT_CENTER),
                    );
                    let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if response.lost_focus() {
                        let name = name.trim();
                        if !cancelled && !name.is_empty() {
                            self.settings.profiles[active].name =
                                self.unique_profile(name, Some(active));
                        }
                    } else {
                        response.request_focus();
                        self.profile_rename = Some(name);
                    }
                } else {
                    let names: Vec<String> = self
                        .settings
                        .profiles
                        .iter()
                        .map(|p| p.name.clone())
                        .collect();
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    let mut selected = active;
                    if widgets::dropdown(ui, "profile", width, &names, &mut selected) {
                        self.settings.active_profile = selected;
                        self.note = None;
                    }
                }
                let more = widgets::icon_button(
                    ui,
                    icons::DOTS_THREE,
                    self.t("Profil verwalten", "Manage profile"),
                );
                egui::Popup::menu(&more).show(|ui| {
                    ui.set_min_width(200.0);
                    if ui.button(self.t("Neues Profil", "New profile")).clicked() {
                        let name = self.unique_profile(self.t("Profil", "Profile"), None);
                        self.add_profile(Profile {
                            name,
                            clicker: ClickerConfig::default(),
                        });
                    }
                    if ui.button(self.t("Duplizieren", "Duplicate")).clicked() {
                        let mut copy = self.settings.profiles[active].clone();
                        let name = format!("{} ({})", copy.name, self.t("Kopie", "copy"));
                        copy.name = self.unique_profile(&name, None);
                        self.add_profile(copy);
                    }
                    if ui.button(self.t("Umbenennen", "Rename")).clicked() {
                        self.profile_rename = Some(self.settings.profiles[active].name.clone());
                    }
                    if ui
                        .button(self.t("Auf Standardwerte zurücksetzen", "Reset to defaults"))
                        .clicked()
                    {
                        let old = std::mem::take(&mut self.settings.profiles[active].clicker);
                        let text = self.t("Profil zurückgesetzt", "Profile reset");
                        self.show_toast(text.into(), Some(Undo::Clicker(active, Box::new(old))));
                    }
                    if self.settings.profiles.len() > 1 {
                        ui.separator();
                        let delete =
                            egui::RichText::new(self.t("Profil löschen", "Delete profile"))
                                .color(palette(ui).red);
                        if ui.button(delete).clicked() {
                            let profile = self.settings.profiles.remove(active);
                            // Another list may now sit at the same index.
                            self.marked_positions.clear();
                            self.settings.active_profile =
                                active.min(self.settings.profiles.len() - 1);
                            let text = if self.german {
                                format!("Profil „{}“ gelöscht", profile.name)
                            } else {
                                format!("Profile “{}” deleted", profile.name)
                            };
                            self.show_toast(text, Some(Undo::Profile(active, Box::new(profile))));
                        }
                    }
                });
            });
        });
    }

    fn add_profile(&mut self, profile: Profile) {
        self.settings.profiles.push(profile);
        self.settings.active_profile = self.settings.profiles.len() - 1;
    }

    fn unique_profile(&self, wanted: &str, keep: Option<usize>) -> String {
        let taken = |name: &str| {
            self.settings
                .profiles
                .iter()
                .enumerate()
                .any(|(i, p)| Some(i) != keep && p.name == name)
        };
        if !taken(wanted) {
            return wanted.to_owned();
        }
        (2..)
            .map(|n| format!("{wanted} ({n})"))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }

    fn input_section(&mut self, ui: &mut Ui, c: &mut ClickerConfig) {
        self.target_rows(ui, c);
        let mut double = usize::from(c.double);
        form_row(ui, self.t("Klickart", "Click type"), |ui| {
            let labels = [self.t("Einfach", "Single"), self.t("Doppelt", "Double")];
            if segmented(ui, "double", &labels, &mut double) {
                c.double = double == 1;
            }
        });
        form_row(ui, self.t("Haltedauer", "Press length"), |ui| {
            widgets::number_u64(ui, "press", &mut c.press_ms, 1, 1000, 72.0);
            ui.label("ms");
        });
        let used = c.press_duration_ms();
        if used < c.press_ms {
            let text = if self.german {
                format!("Bei diesem Intervall nur {used} ms.")
            } else {
                format!("Only {used} ms at this interval.")
            };
            hint(ui, &text);
        } else {
            hint(
                ui,
                self.t(
                    "Erhöhen, wenn ein Spiel Anschläge verschluckt.",
                    "Raise it if a game misses presses.",
                ),
            );
        }
    }

    fn target_rows(&mut self, ui: &mut Ui, c: &mut ClickerConfig) {
        let mut kind = usize::from(matches!(c.target, Target::Key(_)));
        form_row(ui, self.t("Eingabe", "Input"), |ui| {
            let labels = [self.t("Maus", "Mouse"), self.t("Tastatur", "Keyboard")];
            if segmented(ui, "input", &labels, &mut kind) {
                c.target = if kind == 0 {
                    Target::Mouse(MouseButton::Left)
                } else {
                    Target::Key(KeyStroke::default())
                };
            }
        });
        match c.target {
            Target::Mouse(button) => {
                let mut selected = BUTTONS.iter().position(|b| *b == button).unwrap_or(0);
                form_row(ui, self.t("Maustaste", "Mouse button"), |ui| {
                    if widgets::dropdown(ui, "button", 216.0, &self.button_labels(), &mut selected)
                    {
                        c.target = Target::Mouse(BUTTONS[selected]);
                    }
                });
            }
            Target::Key(key) => {
                form_row(ui, self.t("Taste", "Key"), |ui| {
                    let placeholder = self.t("Taste wählen …", "Choose a key …");
                    if self.key_field(ui, KeyField::ClickerKey, key, placeholder, true) {
                        c.target = Target::Key(KeyStroke::default());
                    }
                });
                self.field_note_for(ui, KeyField::ClickerKey);
            }
        }
    }

    fn interval_row(&mut self, ui: &mut Ui, c: &mut ClickerConfig) {
        form_row(ui, self.t("Alle", "Every"), |ui| {
            time_field(ui, "interval", &mut c.interval_ms, 1, DAY_MS);
            let per_second = 1000.0 / c.interval_ms.max(1) as f64;
            let rate = if per_second >= 1.0 {
                format!(
                    "{} {}",
                    number_text(per_second, self.german),
                    self.t("pro Sekunde", "per second")
                )
            } else {
                format!(
                    "{} {}",
                    number_text(per_second * 60.0, self.german),
                    self.t("pro Minute", "per minute")
                )
            };
            hint(ui, &rate);
        });
        if c.interval_ms < 10 {
            hint(
                ui,
                self.t(
                    "Unter 10 ms reagieren manche Programme nicht mehr zuverlässig.",
                    "Below 10 ms some programs stop responding reliably.",
                ),
            );
        }
    }

    fn jitter_row(&mut self, ui: &mut Ui, c: &mut ClickerConfig) {
        form_row(ui, self.t("Zufall ±", "Random ±"), |ui| {
            let max = c.interval_ms.saturating_sub(1);
            widgets::number_u64(ui, "jitter", &mut c.jitter_ms, 0, DAY_MS, 72.0);
            c.jitter_ms = c.jitter_ms.min(max);
            ui.label("ms");
            if c.jitter_ms > 0 {
                hint(
                    ui,
                    &format!(
                        "{}–{} ms",
                        c.interval_ms - c.jitter_ms,
                        c.interval_ms + c.jitter_ms
                    ),
                );
            }
        });
    }

    /// Whether the clicker hotkey toggles or has to be held.
    fn hotkey_mode_row(&mut self, ui: &mut Ui) {
        let Some(key) = hotkeys::get(&self.settings, Owner::Toggle).and_then(hotkeys::parse) else {
            return;
        };
        let modified = key.ctrl || key.alt || key.shift || key.win;
        // A combination would not fit the label column.
        let label = if modified {
            "Hotkey".to_owned()
        } else {
            format!("Hotkey {}", hotkeys::label(key, self.german))
        };
        let mut mode = usize::from(self.settings.hold_to_click);
        form_row(ui, &label, |ui| {
            let labels = [
                self.t("Start/Stopp", "Start/stop"),
                self.t("Gedrückt halten", "Hold"),
            ];
            if segmented(ui, "hotkey_mode", &labels, &mut mode) {
                self.settings.hold_to_click = mode == 1;
            }
        });
        if modified && self.settings.hold_to_click {
            widgets::field_note(
                ui,
                false,
                self.t(
                    "Strg, Alt, Umschalt oder Win aus dem Hotkey wirken auf die Klicks mit.",
                    "Ctrl, Alt, Shift or Win from the hotkey also apply to the clicks.",
                ),
            );
        }
    }

    fn place_row(&mut self, ui: &mut Ui, c: &mut ClickerConfig) {
        let mut mode = usize::from(c.use_positions);
        form_row(ui, self.t("Ort", "Where"), |ui| {
            let labels = [
                self.t("Mauszeiger", "Pointer"),
                self.t("Feste Positionen", "Fixed positions"),
            ];
            if segmented(ui, "where", &labels, &mut mode) {
                c.use_positions = mode == 1;
            }
        });
    }

    fn position_section(&mut self, ui: &mut Ui, c: &mut ClickerConfig, locked: bool) {
        widgets::section(ui, self.t("Position", "Position"));
        ui.add_enabled_ui(!locked, |ui| self.place_row(ui, c));
        if !c.use_positions {
            return;
        }
        // The marks belong to one profile's list.
        let profile = self.settings.active_profile;
        let id = Id::unique("marked_profile");
        if ui.data(|d| d.get_temp::<usize>(id)) != Some(profile) {
            ui.data_mut(|d| d.insert_temp(id, profile));
            self.marked_positions.clear();
        }
        let p = palette(ui);
        let status = self.status();
        let active =
            (self.running == Some(JobId::Clicker) && status.clicks > 0).then_some(status.position);
        let mut remove = None;
        let mut remove_marked = false;
        let mut swap = None;
        let mut pick = None;
        egui::Frame::new()
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(8)
            .inner_margin(4)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                if c.positions.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(self.t("Noch keine Position", "No position yet"));
                        hint(
                            ui,
                            self.t(
                                "Wähle eine Stelle am Bildschirm aus.",
                                "Pick a spot on the screen.",
                            ),
                        );
                        ui.add_space(8.0);
                    });
                }
                let count = c.positions.len();
                for (i, point) in c.positions.iter_mut().enumerate() {
                    let row = ui.available_rect_before_wrap();
                    let row = egui::Rect::from_min_size(row.min, vec2(row.width(), 32.0));
                    // Behind the fields, so they keep their own clicks.
                    let click = ui.interact(row, Id::unique(("position", i)), Sense::click());
                    if click.clicked() && !locked {
                        let modifiers = ui.input(|input| input.modifiers);
                        if modifiers.shift {
                            self.marked_positions.extend(i, 1);
                        } else if modifiers.command {
                            self.marked_positions.toggle(i, 1);
                        } else if self.marked_positions.is_only(i, 1) {
                            self.marked_positions.clear();
                        } else {
                            self.marked_positions.set(i, 1);
                        }
                    }
                    if self.marked_positions.contains(i) {
                        widgets::fill_row(ui, row, p.surface_3);
                    }
                    if active == Some(i) {
                        widgets::fill_row(ui, row, p.accent_tint);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(row.min, vec2(3.0, row.height())),
                            1.0,
                            p.accent,
                        );
                    }
                    ui.allocate_ui_with_layout(
                        row.size(),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add_space(8.0);
                            ui.add_sized(
                                [16.0, 28.0],
                                egui::Label::new(
                                    egui::RichText::new((i + 1).to_string())
                                        .font(theme::mono(12.0))
                                        .color(p.muted),
                                ),
                            );
                            ui.add_enabled_ui(!locked, |ui| {
                                ui.label("X");
                                widgets::number_i32(ui, ("pos_x", i), &mut point.x, 56.0);
                                ui.label("Y");
                                widgets::number_i32(ui, ("pos_y", i), &mut point.y, 56.0);
                                if widgets::icon_button(
                                    ui,
                                    icons::CROSSHAIR_SIMPLE,
                                    self.t("Neu wählen", "Pick again"),
                                )
                                .clicked()
                                {
                                    pick = Some(PickTarget::Position(i));
                                }
                                ui.add_enabled_ui(i > 0, |ui| {
                                    if widgets::icon_button(
                                        ui,
                                        icons::ARROW_UP,
                                        self.t("Nach oben", "Move up"),
                                    )
                                    .clicked()
                                    {
                                        swap = Some((i, i - 1));
                                    }
                                });
                                ui.add_enabled_ui(i + 1 < count, |ui| {
                                    if widgets::icon_button(
                                        ui,
                                        icons::ARROW_DOWN,
                                        self.t("Nach unten", "Move down"),
                                    )
                                    .clicked()
                                    {
                                        swap = Some((i, i + 1));
                                    }
                                });
                                if widgets::icon_button(
                                    ui,
                                    icons::X,
                                    self.t("Position entfernen", "Remove position"),
                                )
                                .clicked()
                                {
                                    remove = Some(i);
                                }
                            });
                        },
                    );
                    if !system::on_screen(*point) {
                        widgets::field_note(
                            ui,
                            true,
                            self.t("Liegt außerhalb aller Bildschirme.", "Outside all screens."),
                        );
                    }
                }
            });
        ui.add_enabled_ui(!locked, |ui| {
            ui.horizontal(|ui| {
                let label = format!(
                    "{} {}",
                    icons::CROSSHAIR_SIMPLE,
                    self.t("Position wählen", "Pick position")
                );
                if ui.button(label).clicked() {
                    pick = Some(PickTarget::NewPosition);
                }
                let marked = self.marked_positions.len();
                if marked > 0 {
                    let label = format!(
                        "{} {} ({marked})",
                        icons::TRASH,
                        self.t("Ausgewählte entfernen", "Remove selected")
                    );
                    remove_marked = ui.button(label).clicked();
                }
            });
        });
        // Keys only act on the list while no field has the keyboard.
        if !locked
            && self.marked_positions.len() > 0
            && ui.ctx().memory(|m| m.focused().is_none())
            && !egui::Popup::is_any_open(ui.ctx())
        {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
                remove_marked = true;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::A)) {
                self.marked_positions.all(c.positions.len());
            }
        }
        hint(
            ui,
            self.t(
                "Pro Intervall wird die nächste Position angeklickt, danach wieder die erste.",
                "Each interval clicks the next position, then starts over.",
            ),
        );
        if let Some((a, b)) = swap {
            c.positions.swap(a, b);
            self.marked_positions.clear();
        }
        if remove_marked {
            let index = self.settings.active_profile;
            let mut old = c.clone();
            old.use_positions = true;
            let items = self.marked_positions.items();
            let before = c.positions.len();
            selection::remove(&mut c.positions, &items);
            let n = before - c.positions.len();
            self.marked_positions.clear();
            let text = match (n, self.german) {
                (1, true) => "Position entfernt".to_owned(),
                (1, false) => "Position removed".to_owned(),
                (n, true) => format!("{n} Positionen entfernt"),
                (n, false) => format!("{n} positions removed"),
            };
            self.show_toast(text, Some(Undo::Clicker(index, Box::new(old))));
        }
        if let Some(i) = remove {
            self.remove_position(c, i);
        }
        if let Some(target) = pick {
            self.pick_for(ui, c, target);
        }
    }

    fn limit_section(&mut self, ui: &mut Ui, c: &mut ClickerConfig) {
        widgets::section(ui, self.t("Start und Ende", "Start and end"));
        self.hotkey_mode_row(ui);
        form_row(ui, self.t("Vorlauf", "Start delay"), |ui| {
            let mut seconds = c.start_delay_ms / 1000;
            if widgets::number_u64(ui, "delay", &mut seconds, 0, 60, 72.0) {
                c.start_delay_ms = seconds * 1000;
            }
            ui.label("s");
        });
        let mut kind = match c.limit {
            Limit::None => 0,
            Limit::Count(_) => 1,
            Limit::Seconds(_) => 2,
        };
        form_row(ui, self.t("Stoppen", "Stop"), |ui| {
            let labels = [
                self.t("Manuell", "Manually"),
                self.t("Anzahl", "Count"),
                self.t("Dauer", "Duration"),
            ];
            if segmented(ui, "limit", &labels, &mut kind) {
                c.limit = match kind {
                    1 => Limit::Count(100),
                    2 => Limit::Seconds(60),
                    _ => Limit::None,
                };
            }
        });
        match &mut c.limit {
            Limit::None => {}
            Limit::Count(n) => {
                let unit = match c.target {
                    Target::Mouse(_) => self.t("Klicks", "clicks"),
                    Target::Key(_) => self.t("Tastendrücke", "key presses"),
                };
                form_row(ui, "", |ui| {
                    widgets::number_u64(ui, "count", n, 1, 1_000_000_000, 96.0);
                    ui.label(unit);
                });
            }
            Limit::Seconds(s) => {
                form_row(ui, "", |ui| {
                    let mut ms = *s * 1000;
                    time_field(ui, "duration", &mut ms, 1000, DAY_MS);
                    *s = (ms / 1000).max(1);
                });
            }
        }
    }
}

/// Options that act on a run but have no control in the compact form.
fn extras(c: &ClickerConfig, german: bool) -> Vec<String> {
    let t = |de: &'static str, en: &'static str| if german { de } else { en };
    let mouse = matches!(c.target, Target::Mouse(_));
    let mut list = Vec::new();
    if c.double {
        list.push(
            if mouse {
                t("Doppelklick", "double click")
            } else {
                t("doppelt drücken", "double press")
            }
            .to_owned(),
        );
    }
    if c.press_ms != DEFAULT_PRESS_MS {
        let press = duration(c.press_ms, german);
        list.push(format!("{} {press}", t("Haltedauer", "press length")));
    }
    if c.jitter_ms > 0 {
        let jitter = duration(c.jitter_ms, german);
        list.push(format!("{} ±{jitter}", t("Zufall", "random")));
    }
    if c.start_delay_ms > 0 {
        let delay = duration(c.start_delay_ms, german);
        list.push(format!("{} {delay}", t("Vorlauf", "start delay")));
    }
    match c.limit {
        Limit::None => {}
        Limit::Count(n) => {
            let unit = if mouse {
                t("Klicks", "clicks")
            } else {
                t("Tastendrücken", "key presses")
            };
            list.push(format!("{} {n} {unit}", t("Stopp nach", "stop after")));
        }
        Limit::Seconds(seconds) => {
            let time = duration(seconds * 1000, german);
            list.push(format!("{} {time}", t("Stopp nach", "stop after")));
        }
    }
    list
}

fn number_text(v: f64, german: bool) -> String {
    let mut s = format!("{v:.1}");
    if s.ends_with(".0") {
        s.truncate(s.len() - 2);
    }
    if german {
        s = s.replace('.', ",");
    }
    s
}

/// A number with a unit selector over a value stored in milliseconds.
pub fn time_field(ui: &mut Ui, id: &str, ms: &mut u64, min: u64, max: u64) {
    const UNITS: [(&str, u64); 4] = [("ms", 1), ("s", 1000), ("min", 60_000), ("h", 3_600_000)];
    let key = egui::Id::unique(("unit", id));
    let stored: Option<usize> = ui.data(|d| d.get_temp(key));
    // The largest unit that still shows the value exactly.
    let fitting = (0..UNITS.len())
        .rev()
        .find(|&i| *ms >= UNITS[i].1 && ms.is_multiple_of(UNITS[i].1))
        .unwrap_or(0);
    let unit = stored
        .filter(|&i| ms.is_multiple_of(UNITS[i].1))
        .unwrap_or(fitting);
    let factor = UNITS[unit].1;
    let mut value = *ms / factor;
    if widgets::number_u64(ui, id, &mut value, min.div_ceil(factor), max / factor, 72.0) {
        *ms = value * factor;
    }
    let mut selected = unit;
    let labels = UNITS.map(|u| u.0);
    if widgets::dropdown(ui, (id, "unit"), 56.0, &labels, &mut selected) {
        *ms = (value.saturating_mul(UNITS[selected].1)).clamp(min, max);
    }
    ui.data_mut(|d| d.insert_temp(key, selected));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_options_the_compact_form_hides() {
        let mut c = ClickerConfig {
            interval_ms: 500,
            use_positions: true,
            ..ClickerConfig::default()
        };
        assert!(extras(&c, true).is_empty());
        c.press_ms = 80;
        assert_eq!(extras(&c, true), ["Haltedauer 80 ms"]);
        c.press_ms = DEFAULT_PRESS_MS;
        c.double = true;
        c.jitter_ms = 20;
        c.start_delay_ms = 3000;
        c.limit = Limit::Count(100);
        assert_eq!(
            extras(&c, true),
            [
                "Doppelklick",
                "Zufall ±20 ms",
                "Vorlauf 3 s",
                "Stopp nach 100 Klicks"
            ]
        );
        c.limit = Limit::Seconds(90);
        assert_eq!(extras(&c, false)[3], "stop after 01:30");
    }
}
