//! Settings, license texts and the key field widget.

use eframe::egui::{self, Align, Align2, Key, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

use super::app::{App, KeyField, View};
use super::theme::{self, palette};
use super::widgets::{self, form_row, form_row_width, hint, segmented};
use crate::hotkeys::{self, Owner};
use crate::model::{Hotkeys, KeyStroke, Language, Motion, ThemeChoice};

const HOTKEY_LABEL: f32 = 176.0;

impl App {
    /// A field that listens for a key. Returns true if the value should be cleared.
    pub fn key_field(
        &mut self,
        ui: &mut Ui,
        field: KeyField,
        key: KeyStroke,
        placeholder: &str,
        clearable: bool,
    ) -> bool {
        let p = palette(ui);
        let listening = self.capturing(field);
        let width = ui.available_width().min(200.0);
        let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
        let error = self
            .note
            .as_ref()
            .is_some_and(|n| n.field == field && n.error);
        let refused = matches!(field, KeyField::Hotkey(o) if self.hotkeys.refused().contains(&o));
        let border = if listening {
            let t = ui.input(|i| i.time);
            let alpha = if widgets::anim(ui, 1.0) == 0.0 {
                1.0
            } else {
                0.75 - 0.25 * (t * std::f64::consts::TAU / 1.2).cos() as f32
            };
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
            Stroke::new(2.0, p.accent.gamma_multiply(alpha))
        } else if error || refused {
            Stroke::new(1.0, p.red)
        } else if response.hovered() || response.has_focus() {
            Stroke::new(1.0, p.muted)
        } else {
            Stroke::new(1.0, p.border_strong)
        };
        ui.painter()
            .rect(rect, 6.0, p.input_bg, border, StrokeKind::Inside);

        let disabled = !ui.is_enabled();
        if listening {
            let text = self.t("Tasten drücken … (Esc)", "Press keys … (Esc)");
            ui.painter().text(
                rect.left_center() + vec2(8.0, 0.0),
                Align2::LEFT_CENTER,
                text,
                theme::regular(13.0),
                p.muted,
            );
        } else if key.vk == 0 {
            ui.painter().text(
                rect.left_center() + vec2(8.0, 0.0),
                Align2::LEFT_CENTER,
                placeholder,
                theme::regular(13.0),
                p.muted,
            );
        } else {
            let text = hotkeys::label(key, self.german);
            let color = if disabled { p.disabled } else { p.text };
            let galley = ui.painter().layout_no_wrap(text, theme::mono(12.0), color);
            let cap = egui::Rect::from_min_size(
                pos2(rect.left() + 4.0, rect.center().y - 10.0),
                vec2(galley.size().x + 12.0, 20.0),
            );
            ui.painter().rect_filled(cap, 4.0, p.surface_3);
            ui.painter()
                .galley(cap.center() - galley.size() / 2.0, galley, color);
        }
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !disabled, placeholder));
        if response.clicked() && !listening {
            let ctx = ui.ctx().clone();
            self.start_key_capture(&ctx, field);
        }
        let mut clear = clearable
            && response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
        if clearable && key.vk != 0 {
            clear |= widgets::icon_button(ui, icons::X, self.t("Entfernen", "Remove")).clicked();
        }
        clear
    }

    /// The warning or error that belongs to a key field.
    pub fn field_note_for(&mut self, ui: &mut Ui, field: KeyField) {
        let refused = matches!(field, KeyField::Hotkey(o) if self.hotkeys.refused().contains(&o));
        let Some(note) = self.note.as_ref().filter(|n| n.field == field) else {
            if refused {
                let text = self.t(
                    "Von einem anderen Programm belegt. Wähle eine andere Kombination.",
                    "Taken by another program. Choose another combination.",
                );
                widgets::field_note(ui, true, text);
            }
            return;
        };
        let (error, text, take_over) = (note.error, note.text.clone(), note.take_over);
        widgets::field_note(ui, error, &text);
        if let (Some((other, key)), KeyField::Hotkey(owner)) = (take_over, field)
            && ui.link(self.t("Hier verwenden", "Use here")).clicked()
        {
            hotkeys::set(&mut self.settings, other, None);
            self.note = None;
            self.assign_hotkey(owner, key);
        }
    }

    pub fn settings_view(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("settings")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(720.0));
                ui.add_space(16.0);
                ui.label(egui::RichText::new(self.t("Einstellungen", "Settings")).heading());

                widgets::section(ui, self.t("Globale Hotkeys", "Global hotkeys"));
                ui.add_enabled_ui(!self.busy(), |ui| self.hotkey_rows(ui));

                widgets::section(ui, self.t("Aufnahme", "Recording"));
                let label = self.t("Mausbewegung aufnehmen", "Record mouse movement");
                widgets::switch(ui, &mut self.settings.record_mouse_path, label);
                hint(
                    ui,
                    self.t(
                        "Zeichnet den ganzen Weg des Mauszeigers auf.",
                        "Records the full path of the pointer.",
                    ),
                );

                widgets::section(ui, self.t("Fenster", "Window"));
                let label = self.t(
                    "Schließen minimiert in den Infobereich",
                    "Closing hides to the notification area",
                );
                widgets::switch(ui, &mut self.settings.close_to_tray, label);
                let label = self.t("Immer im Vordergrund", "Always on top");
                widgets::switch(ui, &mut self.settings.always_on_top, label);

                widgets::section(ui, self.t("Darstellung", "Appearance"));
                self.appearance_rows(ui);

                widgets::section(ui, self.t("Über", "About"));
                ui.label(format!(
                    "Universal Autoclicker {}",
                    env!("CARGO_PKG_VERSION")
                ));
                ui.horizontal(|ui| {
                    if ui
                        .button(self.t("Lizenzen anzeigen", "Show licenses"))
                        .clicked()
                    {
                        self.set_view(View::Licenses);
                    }
                    if ui
                        .button(self.t("Datenordner öffnen", "Open data folder"))
                        .clicked()
                    {
                        self.open_data_folder();
                    }
                });
                ui.add_space(24.0);
            });
    }

    fn hotkey_rows(&mut self, ui: &mut Ui) {
        let rows = [
            (
                Owner::Toggle,
                self.t("Klicker starten/stoppen", "Start/stop clicker"),
            ),
            (
                Owner::Record,
                self.t("Aufnahme starten/beenden", "Start/finish recording"),
            ),
            (Owner::Pause, self.t("Pausieren/fortsetzen", "Pause/resume")),
            (Owner::Stop, self.t("Not-Stopp", "Emergency stop")),
        ];
        for (owner, label) in rows {
            let key = hotkeys::get(&self.settings, owner)
                .and_then(hotkeys::parse)
                .unwrap_or_default();
            let field = KeyField::Hotkey(owner);
            form_row_width(ui, HOTKEY_LABEL, label, |ui| {
                let placeholder = self.t("Hotkey festlegen", "Set hotkey");
                // The emergency stop can be changed but never removed.
                if self.key_field(ui, field, key, placeholder, owner != Owner::Stop) {
                    hotkeys::set(&mut self.settings, owner, None);
                    self.note = None;
                }
            });
            self.field_note_for(ui, field);
        }
        hint(ui, self.t(
            "Der Not-Stopp stoppt sofort alles: Klicker, Makro, Aufnahme und Vorlauf.",
            "The emergency stop ends everything at once: clicker, macro, recording and start delay.",
        ));
        if ui
            .button(self.t(
                "Standard-Hotkeys wiederherstellen",
                "Restore default hotkeys",
            ))
            .clicked()
        {
            self.settings.hotkeys = Hotkeys::default();
            self.note = None;
        }
    }

    fn appearance_rows(&mut self, ui: &mut Ui) {
        form_row(ui, self.t("Sprache", "Language"), |ui| {
            let labels = ["System", "Deutsch", "English"];
            let values = [Language::System, Language::German, Language::English];
            let mut selected = values
                .iter()
                .position(|v| *v == self.settings.language)
                .unwrap_or(0);
            if widgets::dropdown(ui, "language", 160.0, &labels, &mut selected) {
                self.settings.language = values[selected];
                self.note = None;
            }
        });
        form_row(ui, "Design", |ui| {
            let labels = ["System", self.t("Hell", "Light"), self.t("Dunkel", "Dark")];
            let values = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];
            let mut selected = values
                .iter()
                .position(|v| *v == self.settings.theme)
                .unwrap_or(0);
            if segmented(ui, "theme", &labels, &mut selected) {
                self.settings.theme = values[selected];
            }
        });
        form_row(ui, self.t("Animationen", "Animations"), |ui| {
            let labels = ["System", self.t("An", "On"), self.t("Reduziert", "Reduced")];
            let values = [Motion::System, Motion::On, Motion::Reduced];
            let mut selected = values
                .iter()
                .position(|v| *v == self.settings.motion)
                .unwrap_or(0);
            if segmented(ui, "motion", &labels, &mut selected) {
                self.settings.motion = values[selected];
            }
        });
    }

    pub fn licenses_view(&mut self, ui: &mut Ui) {
        ui.add_space(16.0);
        let back = format!(
            "{} {}",
            icons::CARET_LEFT,
            self.t("Einstellungen", "Settings")
        );
        if ui.button(back).clicked() {
            self.set_view(View::Settings);
        }
        egui::ScrollArea::vertical()
            .id_salt("licenses")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
                    for (title, text) in [
                        (
                            "IBM Plex Sans, IBM Plex Mono",
                            include_str!("../../assets/licenses/IBM-Plex-OFL.txt"),
                        ),
                        (
                            "Phosphor Icons",
                            include_str!("../../assets/licenses/Phosphor-MIT.txt"),
                        ),
                    ] {
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(title).font(theme::semibold(13.0)));
                        ui.add(egui::Label::new(egui::RichText::new(text).small()).wrap());
                    }
                });
            });
    }
}
