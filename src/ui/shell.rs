//! Window frame: navigation, status head, status line, toasts and shortcuts.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Id, Key, Layout, Margin, Modifiers, Rect, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use egui_phosphor::regular as icons;

use super::app::{App, Blocked, Capture, KeyField, PickTarget, View};
use super::theme::{self, Palette, palette};
use super::widgets::{self, Secondary, Transport};
use crate::engine::{JobId, Status};
use crate::hotkeys;
use crate::model::{Limit, PressMode, Target};
use crate::win::input;

#[derive(Clone, Copy, PartialEq)]
enum Head {
    Idle,
    Countdown,
    Running(JobId),
    Paused(JobId),
    Recording,
    Picking,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, root: &mut Ui, _: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.shortcuts(&ctx);
        self.update_title(&ctx);
        let p = palette(root);
        let size = root.max_rect().size();
        let bare = |fill: Color32| egui::Frame::new().fill(fill);

        egui::Panel::top("nav")
            .exact_size(36.0)
            .frame(bare(p.surface))
            .show(root, |ui| self.nav(ui));
        egui::Panel::top("head")
            .exact_size(72.0)
            .frame(bare(p.surface))
            .show_separator_line(false)
            .show(root, |ui| self.head(ui));
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(bare(p.surface))
            .show(root, |ui| self.status_line(ui));
        egui::CentralPanel::default()
            .frame(bare(p.bg).inner_margin(Margin::symmetric(16, 0)))
            .show(root, |ui| {
                let time = widgets::anim(ui, 0.12);
                let fade = if time == 0.0 {
                    1.0
                } else {
                    (self.view_since.elapsed().as_secs_f32() / time).min(1.0)
                };
                if fade < 1.0 {
                    ui.ctx().request_repaint();
                }
                ui.set_opacity(fade);
                self.alerts(ui);
                match self.view {
                    View::Clicker => self.clicker_view(ui),
                    View::Macros => self.macros_view(ui),
                    View::Editor(id) => self.editor_view(ui, id),
                    View::Settings => self.settings_view(ui),
                    View::Licenses => self.licenses_view(ui),
                }
            });
        self.fit_window(&ctx, size);
        self.toast_area(&ctx);
    }

    fn on_exit(&mut self) {
        self.shutdown();
    }
}

impl App {
    fn update_title(&mut self, ctx: &egui::Context) {
        let state = match self.head_state() {
            Head::Idle | Head::Picking => None,
            Head::Countdown => Some(self.t("Startet", "Starting")),
            Head::Running(_) => Some(self.t("Läuft", "Running")),
            Head::Paused(_) => Some(self.t("Pausiert", "Paused")),
            Head::Recording => Some(self.t("Nimmt auf", "Recording")),
        };
        let title = match state {
            Some(s) => format!("{s} – Universal Autoclicker"),
            None => "Universal Autoclicker".to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // While a key field listens, the keyboard hook takes the keys.
        if matches!(self.capture, Some(Capture::Key { .. })) {
            if ctx.input(|i| i.pointer.any_pressed()) {
                self.cancel_key_capture();
            }
            return;
        }
        let ctrl = |key| ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, key));
        if ctrl(Key::Num1) {
            self.set_view(View::Clicker);
        }
        if ctrl(Key::Num2) {
            self.set_view(View::Macros);
        }
        if ctrl(Key::Comma) {
            self.set_view(View::Settings);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowLeft)) {
            self.back();
        }
        if matches!(self.view, View::Macros | View::Editor(_)) {
            if ctrl(Key::R) {
                self.toggle_recording(ctx);
            }
            if ctrl(Key::N) && !self.busy() {
                let id = self.new_macro();
                self.set_view(View::Editor(id));
                self.editor.rename = self.macro_ref(id).map(|m| m.name.clone());
                self.editor.rename_focus = true;
            }
        }
        if ctx.memory(|m| m.focused().is_none())
            && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            if self.head_state() == Head::Countdown {
                self.stop_run();
            } else if self.editor.expanded.is_some() && matches!(self.view, View::Editor(_)) {
                self.editor.expanded = None;
            } else if self.editor.selection.len() > 1 && matches!(self.view, View::Editor(_)) {
                self.editor.selection.clear();
            } else {
                self.back();
            }
        }
    }

    fn back(&mut self) {
        match self.view {
            View::Editor(_) => self.set_view(View::Macros),
            View::Licenses => self.set_view(View::Settings),
            _ => {}
        }
    }

    fn head_state(&self) -> Head {
        match &self.capture {
            Some(Capture::Record(_)) => return Head::Recording,
            Some(Capture::Pick { .. }) => return Head::Picking,
            _ => {}
        }
        match self.running {
            Some(_) if self.status().starts_at.is_some() => Head::Countdown,
            Some(job) if self.paused => Head::Paused(job),
            Some(job) => Head::Running(job),
            None => Head::Idle,
        }
    }

    fn nav(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        let rect = ui.max_rect();
        let tabs = [
            (View::Clicker, self.t("Klicker", "Clicker")),
            (View::Macros, self.t("Makros", "Macros")),
        ];
        let macros_open = matches!(self.view, View::Macros | View::Editor(_));
        let settings_open = matches!(self.view, View::Settings | View::Licenses);
        let mut x = rect.left() + 4.0;
        let mut underline = (0.0, 0.0);
        let mut clicked = None;
        for (view, label) in tabs {
            let active = match view {
                View::Clicker => self.view == View::Clicker,
                _ => macros_open,
            };
            let font = if active {
                theme::semibold(13.0)
            } else {
                theme::regular(13.0)
            };
            let width = ui
                .painter()
                .layout_no_wrap(label.to_owned(), theme::semibold(13.0), p.text)
                .size()
                .x;
            let tab = Rect::from_min_size(pos2(x, rect.top()), vec2(width + 24.0, 36.0));
            let response = ui.interact(tab, Id::unique(("tab", label)), Sense::click());
            response
                .widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, active, label));
            ui.painter().text(
                tab.center(),
                Align2::CENTER_CENTER,
                label,
                font,
                if active || response.hovered() {
                    p.text
                } else {
                    p.muted
                },
            );
            if response.has_focus() {
                ui.painter().rect_stroke(
                    tab.shrink(4.0),
                    4.0,
                    Stroke::new(2.0, p.accent),
                    StrokeKind::Outside,
                );
            }
            if response.clicked() {
                clicked = Some(view);
            }
            if active {
                underline = (tab.left() + 12.0, width);
            }
            x = tab.right();
        }

        let gear = Rect::from_min_size(
            pos2(rect.right() - 36.0, rect.top() + 4.0),
            vec2(28.0, 28.0),
        );
        let name = self.t("Einstellungen", "Settings");
        if widgets::at(ui, gear, Layout::left_to_right(Align::Center), |ui| {
            widgets::icon_button(ui, icons::GEAR_SIX, name).clicked()
        }) {
            clicked = Some(View::Settings);
        }
        if settings_open {
            underline = (gear.left() + 4.0, 20.0);
        }

        let time = widgets::anim(ui, 0.18);
        let x = ui
            .ctx()
            .animate_value_with_time(Id::unique("underline_x"), underline.0, time);
        let w = ui
            .ctx()
            .animate_value_with_time(Id::unique("underline_w"), underline.1, time);
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(x, rect.bottom() - 2.0), vec2(w, 2.0)),
            1.0,
            p.accent,
        );
        if let Some(view) = clicked {
            self.set_view(view);
        }
    }

    fn head(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        let rect = ui.max_rect();
        let state = self.head_state();
        let status = self.status();

        let time = widgets::anim(ui, 0.2);
        let tint = |id: &str, on: bool| {
            ui.ctx()
                .animate_bool_with_time(Id::unique(("head", id)), on, time)
        };
        let fill = theme::mix(
            theme::mix(
                theme::mix(
                    p.surface,
                    p.accent_tint,
                    tint("run", matches!(state, Head::Running(_))),
                ),
                p.red_tint,
                tint("rec", state == Head::Recording),
            ),
            p.amber_tint,
            tint(
                "wait",
                matches!(state, Head::Countdown | Head::Picking | Head::Paused(_)),
            ),
        );
        ui.painter().rect_filled(rect, 0.0, fill);
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, p.border),
        );

        let left = rect.left() + 16.0;
        let line1 = rect.top() + 20.0;
        let line2 = rect.top() + 48.0;
        let button = Rect::from_min_size(
            pos2(rect.right() - 16.0 - 132.0, rect.center().y - 20.0),
            vec2(132.0, 40.0),
        );
        let secondary = match state {
            Head::Running(_) if self.pausable() => {
                Some((Secondary::Pause, self.t("Pausieren", "Pause")))
            }
            Head::Paused(_) => Some((Secondary::Stop, self.t("Stoppen", "Stop"))),
            _ => None,
        };
        let side = Rect::from_min_size(pos2(button.left() - 48.0, button.top()), vec2(40.0, 40.0));
        // Text must not run into the buttons.
        let text_end = secondary.map_or(button.left(), |_| side.left()) - 8.0;
        let painter = ui.painter_at(Rect::from_min_max(rect.min, pos2(text_end, rect.bottom())));
        let text = |x: f32, y: f32, value: &str, font: egui::FontId, color: Color32| {
            painter.text(pos2(x, y), Align2::LEFT_CENTER, value, font, color)
        };

        let mut transport = None;
        match state {
            Head::Idle => {
                painter.circle_stroke(pos2(left + 5.0, line1), 4.5, Stroke::new(1.5, p.muted));
                text(
                    left + 18.0,
                    line1,
                    self.t("Bereit", "Ready"),
                    theme::semibold(13.0),
                    p.text,
                );
                text(left, line2, &self.summary(), theme::regular(13.0), p.muted);
                let target = self.target;
                let possible = target.is_none_or(|id| self.macro_ref(id).is_some())
                    && !(self.view == View::Macros && self.settings.macros.is_empty())
                    && self.blocked(target).is_none();
                transport = Some((Transport::Start, self.t("Starten", "Start"), possible));
            }
            Head::Countdown => {
                let starts = status.starts_at.unwrap_or_else(Instant::now);
                let remaining = starts
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32();
                let total = self.settings.profiles[self.settings.active_profile]
                    .clicker
                    .start_delay_ms as f32
                    / 1000.0;
                let center = pos2(left + 24.0, rect.center().y);
                let share = (remaining / total.max(0.001)).clamp(0.0, 1.0);
                let points: Vec<_> = (0..=48)
                    .map(|i| {
                        let a = (i as f32 / 48.0 * share) * std::f32::consts::TAU
                            - std::f32::consts::FRAC_PI_2;
                        center + 23.0 * vec2(a.cos(), a.sin())
                    })
                    .collect();
                painter.add(egui::Shape::line(points, Stroke::new(2.0, p.amber)));
                let seconds = remaining.ceil() as u64;
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    seconds.to_string(),
                    theme::mono_medium(if seconds > 99 { 18.0 } else { 26.0 }),
                    p.text,
                );
                let title = if self.german {
                    format!("Startet in {seconds} s")
                } else {
                    format!("Starting in {seconds} s")
                };
                text(
                    left + 60.0,
                    line1 + 4.0,
                    &title,
                    theme::semibold(13.0),
                    p.amber,
                );
                let hint = if self.german {
                    "[Esc] bricht ab"
                } else {
                    "[Esc] cancels"
                };
                text(
                    left + 60.0,
                    line2 - 6.0,
                    hint,
                    theme::regular(12.0),
                    p.muted,
                );
                transport = Some((Transport::Stop, self.t("Abbrechen", "Cancel"), true));
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            }
            Head::Running(job) => {
                self.pulse(ui, &painter, pos2(left + 5.0, line1), p, &status, job);
                let end = text(
                    left + 18.0,
                    line1,
                    self.t("Läuft", "Running"),
                    theme::semibold(13.0),
                    p.accent,
                );
                let elapsed = status.elapsed().as_secs();
                let end = text(
                    end.right() + 8.0,
                    line1,
                    &clock(elapsed),
                    theme::mono(12.0),
                    p.muted,
                );
                self.head_counts(
                    ui,
                    &text,
                    &painter,
                    p,
                    left,
                    line1,
                    line2,
                    end.right(),
                    &status,
                    job,
                );
                transport = Some((Transport::Stop, self.t("Stoppen", "Stop"), true));
            }
            Head::Paused(job) => {
                for dx in [2.0, 8.0] {
                    let bar = Rect::from_center_size(pos2(left + dx, line1), vec2(3.0, 11.0));
                    painter.rect_filled(bar, 1.0, p.amber);
                }
                let end = text(
                    left + 18.0,
                    line1,
                    self.t("Pausiert", "Paused"),
                    theme::semibold(13.0),
                    p.amber,
                );
                let end = text(
                    end.right() + 8.0,
                    line1,
                    &clock(status.elapsed().as_secs()),
                    theme::mono(12.0),
                    p.muted,
                );
                self.head_counts(
                    ui,
                    &text,
                    &painter,
                    p,
                    left,
                    line1,
                    line2,
                    end.right(),
                    &status,
                    job,
                );
                transport = Some((Transport::Start, self.t("Fortsetzen", "Resume"), true));
            }
            Head::Recording => {
                let Some(recording) = self.recording() else {
                    return;
                };
                let t = ui.input(|i| i.time);
                let alpha = if widgets::anim(ui, 1.0) == 0.0 {
                    1.0
                } else {
                    0.675 + 0.325 * (t * std::f64::consts::TAU / 1.2).cos() as f32
                };
                painter.circle_filled(pos2(left + 5.0, line1), 5.0, p.red.gamma_multiply(alpha));
                let end = text(
                    left + 18.0,
                    line1,
                    self.t("Nimmt auf", "Recording"),
                    theme::semibold(13.0),
                    p.red,
                );
                let elapsed = recording.started.elapsed().as_secs();
                text(
                    end.right() + 8.0,
                    line1,
                    &clock(elapsed),
                    theme::mono(12.0),
                    p.muted,
                );
                let count = self
                    .macro_ref(recording.macro_id)
                    .map_or(0, |m| m.actions.len());
                let end = text(
                    left,
                    line2,
                    &count.to_string(),
                    theme::mono_medium(20.0),
                    p.text,
                );
                text(
                    end.right() + 6.0,
                    line2 + 2.0,
                    self.t("Aktionen", "actions"),
                    theme::regular(12.0),
                    p.muted,
                );
                transport = Some((Transport::Stop, self.t("Beenden", "Finish"), true));
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            }
            Head::Picking => {
                text(
                    left,
                    line1,
                    icons::CROSSHAIR_SIMPLE,
                    theme::regular(16.0),
                    p.amber,
                );
                text(
                    left + 22.0,
                    line1,
                    self.t("Position wählen", "Pick a position"),
                    theme::semibold(13.0),
                    p.amber,
                );
                let pos = input::cursor_pos();
                let coords = format!("X {}  Y {}", pos.x, pos.y);
                let end = text(left, line2, &coords, theme::mono_medium(20.0), p.text);
                let hint = self.t("Klicken · Esc beendet", "Click · Esc finishes");
                painter.text(
                    pos2(end.right() + 16.0, line2),
                    Align2::LEFT_CENTER,
                    hint,
                    theme::regular(12.0),
                    p.muted,
                );
            }
        }

        if let Some((kind, label, enabled)) = transport {
            let clicked = widgets::at(ui, button, Layout::left_to_right(Align::Center), |ui| {
                if !enabled {
                    ui.disable();
                }
                widgets::transport_button(ui, button, kind, label).clicked()
            });
            if clicked {
                let ctx = ui.ctx().clone();
                match state {
                    Head::Idle => self.start(&ctx, self.target),
                    Head::Recording => self.finish_recording(),
                    Head::Paused(_) => self.toggle_pause(),
                    _ => self.stop_run(),
                }
            }
        }

        if let Some((kind, label)) = secondary {
            let clicked = widgets::at(ui, side, Layout::left_to_right(Align::Center), |ui| {
                widgets::secondary_button(ui, side, kind, label).clicked()
            });
            if clicked {
                match kind {
                    Secondary::Pause => self.toggle_pause(),
                    Secondary::Stop => self.stop_run(),
                }
            }
        }

        if let Some(share) = self.progress(state, &status) {
            let time = widgets::anim(ui, 0.1);
            let share = ui
                .ctx()
                .animate_value_with_time(Id::unique("progress"), share, time);
            let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max);
            ui.painter().rect_filled(line, 0.0, p.border);
            let mut done = line;
            done.set_width(line.width() * share.clamp(0.0, 1.0));
            let color = if matches!(state, Head::Paused(_)) {
                p.amber
            } else {
                p.accent
            };
            ui.painter().rect_filled(done, 0.0, color);
        }
    }

    /// The beat dot: it breathes during fast runs and ripples on single clicks.
    fn pulse(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        center: egui::Pos2,
        p: Palette,
        status: &Status,
        job: JobId,
    ) {
        painter.circle_filled(center, 5.0, p.accent);
        if widgets::anim(ui, 1.0) == 0.0 {
            return;
        }
        let now = ui.input(|i| i.time);
        let interval = self.settings.profiles[self.settings.active_profile]
            .clicker
            .interval_ms;
        if job != JobId::Clicker || interval < 334 {
            let wave = 0.5 - 0.5 * (now * std::f64::consts::TAU / 1.6).cos() as f32;
            painter.circle_stroke(
                center,
                9.0,
                Stroke::new(1.0, p.accent.gamma_multiply(0.25 + 0.35 * wave)),
            );
        } else {
            let id = Id::unique("ripple");
            let (clicks, at) = ui
                .data(|d| d.get_temp::<(u64, f64)>(id))
                .unwrap_or((0, f64::MIN));
            let at = if clicks != status.clicks { now } else { at };
            ui.data_mut(|d| d.insert_temp(id, (status.clicks, at)));
            let t = ((now - at) / 0.4) as f32;
            if (0.0..1.0).contains(&t) {
                let eased = egui::emath::easing::cubic_out(t);
                painter.circle_stroke(
                    center,
                    5.0 + 8.0 * eased,
                    Stroke::new(1.0, p.accent.gamma_multiply(0.6 * (1.0 - eased))),
                );
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }

    #[allow(clippy::too_many_arguments)]
    fn head_counts(
        &self,
        ui: &Ui,
        text: &dyn Fn(f32, f32, &str, egui::FontId, Color32) -> Rect,
        painter: &egui::Painter,
        p: Palette,
        left: f32,
        line1: f32,
        line2: f32,
        after_clock: f32,
        status: &Status,
        job: JobId,
    ) {
        let _ = (ui, painter);
        match job {
            JobId::Clicker => {
                if status.blocked && !self.paused {
                    let hint = self.t(
                        "Wartet: Mauszeiger über diesem Fenster",
                        "Waiting: pointer is over this window",
                    );
                    text(left, line2, hint, theme::regular(13.0), p.text);
                    return;
                }
                let clicker = &self.settings.profiles[self.settings.active_profile].clicker;
                let unit = match clicker.target {
                    Target::Mouse(_) => self.t("Klicks", "clicks"),
                    Target::Key(_) => self.t("Tastendrücke", "key presses"),
                };
                let end = text(
                    left,
                    line2,
                    &group(status.clicks, self.german),
                    theme::mono_medium(20.0),
                    p.text,
                );
                let end = text(
                    end.right() + 6.0,
                    line2 + 2.0,
                    unit,
                    theme::regular(12.0),
                    p.muted,
                );
                let extra = match clicker.limit {
                    Limit::None => return,
                    Limit::Count(n) => format!("{} {}", self.t("von", "of"), group(n, self.german)),
                    Limit::Seconds(s) => {
                        let rest = s.saturating_sub(status.elapsed().as_secs());
                        if self.german {
                            format!("noch {}", clock(rest))
                        } else {
                            format!("{} left", clock(rest))
                        }
                    }
                };
                text(
                    end.right() + 8.0,
                    line2 + 2.0,
                    &extra,
                    theme::regular(12.0),
                    p.muted,
                );
            }
            JobId::Macro(id) => {
                let Some(m) = self.macro_ref(id) else { return };
                text(
                    after_clock + 8.0,
                    line1,
                    &m.name,
                    theme::regular(13.0),
                    p.text,
                );
                let action = status.action.map_or(0, |a| a + 1);
                let run = status.iteration + 1;
                let line = match (self.german, m.repeat) {
                    (true, 0) => format!("Aktion {action}/{}   Durchlauf {run}", m.actions.len()),
                    (true, n) => {
                        format!("Aktion {action}/{}   Durchlauf {run}/{n}", m.actions.len())
                    }
                    (false, 0) => format!("Action {action}/{}   Run {run}", m.actions.len()),
                    (false, n) => format!("Action {action}/{}   Run {run}/{n}", m.actions.len()),
                };
                text(left, line2, &line, theme::mono(13.0), p.text);
            }
        }
    }

    fn progress(&self, state: Head, status: &Status) -> Option<f32> {
        match state {
            Head::Running(JobId::Clicker) | Head::Paused(JobId::Clicker) => {
                match self.settings.profiles[self.settings.active_profile]
                    .clicker
                    .limit
                {
                    Limit::None => None,
                    Limit::Count(n) => Some(status.clicks as f32 / n.max(1) as f32),
                    Limit::Seconds(s) => Some(status.elapsed().as_secs_f32() / s.max(1) as f32),
                }
            }
            Head::Running(JobId::Macro(id)) | Head::Paused(JobId::Macro(id)) => {
                let total = self.macro_ref(id)?.actions.len();
                Some(status.action.map_or(0, |a| a + 1) as f32 / total.max(1) as f32)
            }
            _ => None,
        }
    }

    /// One line that describes what the start button would do.
    fn summary(&self) -> String {
        if let Some(id) = self.target {
            return match self.macro_ref(id) {
                Some(m) => {
                    let n = m.actions.len();
                    match (self.german, n) {
                        (true, 1) => format!("Makro „{}“, 1 Aktion", m.name),
                        (true, n) => format!("Makro „{}“, {n} Aktionen", m.name),
                        (false, 1) => format!("Macro “{}”, 1 action", m.name),
                        (false, n) => format!("Macro “{}”, {n} actions", m.name),
                    }
                }
                None => self.t("Kein Makro ausgewählt", "No macro selected").into(),
            };
        }
        if self.view == View::Macros {
            return self.t("Kein Makro ausgewählt", "No macro selected").into();
        }
        let c = &self.settings.profiles[self.settings.active_profile].clicker;
        let every = duration(c.interval_ms, self.german);
        let what = match c.target {
            Target::Key(key) => {
                let name = hotkeys::label(key, self.german);
                let name = if name.is_empty() {
                    "?".to_owned()
                } else {
                    name
                };
                format!("{} {name}", self.t("Taste", "Key"))
            }
            Target::Mouse(button) => self.click_name(
                button,
                if c.double {
                    PressMode::Double
                } else {
                    PressMode::Click
                },
            ),
        };
        let every = if self.german {
            format!("alle {every}")
        } else {
            format!("every {every}")
        };
        if matches!(c.target, Target::Key(_)) {
            return format!("{what} {every}");
        }
        let place = if !c.use_positions {
            self.t("am Mauszeiger", "at the pointer").to_owned()
        } else if self.german {
            format!("an {} festen Positionen", c.positions.len())
        } else {
            format!("at {} fixed positions", c.positions.len())
        };
        format!("{what} {every} {place}")
    }

    fn status_line(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        let rect = ui.max_rect().shrink2(vec2(16.0, 4.0));
        let german = self.german;
        let key = |c: &str| (!c.is_empty()).then(|| hotkeys::label_of(c, german));
        let stop = self.settings.hotkeys.stop.as_str();
        let estop = (key(stop), self.t("Not-Stopp", "Emergency stop"));
        let pairs: Vec<(Option<String>, &str)> = match self.head_state() {
            Head::Idle => vec![
                (
                    key(&self.settings.hotkeys.toggle),
                    if self.settings.hold_to_click {
                        self.t("Halten", "Hold")
                    } else {
                        self.t("Start/Stopp", "Start/stop")
                    },
                ),
                (
                    key(&self.settings.hotkeys.record),
                    self.t("Aufnahme", "Record"),
                ),
                estop,
            ],
            Head::Running(job) | Head::Paused(job) => {
                let stop_key = match job {
                    JobId::Clicker => key(&self.settings.hotkeys.toggle),
                    JobId::Macro(id) => self
                        .macro_ref(id)
                        .and_then(|m| m.hotkey.as_deref())
                        .and_then(key),
                };
                let pause = if self.paused {
                    self.t("Fortsetzen", "Resume")
                } else {
                    self.t("Pause", "Pause")
                };
                let stop = if self.held_run && job == JobId::Clicker {
                    self.t("Loslassen stoppt", "Release to stop")
                } else {
                    self.t("Stoppen", "Stop")
                };
                vec![
                    (key(&self.settings.hotkeys.pause), pause),
                    (stop_key, stop),
                    estop,
                ]
            }
            Head::Countdown => vec![
                (
                    key(&self.settings.hotkeys.toggle),
                    self.t("Stoppen", "Stop"),
                ),
                estop,
            ],
            Head::Recording => vec![
                (
                    key(&self.settings.hotkeys.record),
                    self.t("Beenden", "Finish"),
                ),
                estop,
            ],
            Head::Picking => {
                let mut pairs = vec![(Some("Esc".to_owned()), self.t("Beenden", "Finish"))];
                if matches!(
                    self.capture,
                    Some(Capture::Pick {
                        target: PickTarget::NewPosition,
                        ..
                    })
                ) {
                    let shift = self.t("Umschalt", "Shift").to_owned();
                    pairs.push((Some(shift), self.t("+ Klick: weitere", "+ click: more")));
                }
                pairs
            }
        };
        let refused = self.hotkeys.refused().len();

        // Pairs are dropped from the left until they fit; the emergency stop stays.
        let width = |label: &str, font| {
            ui.painter()
                .layout_no_wrap(label.to_owned(), font, p.text)
                .size()
                .x
        };
        let sizes: Vec<f32> = pairs
            .iter()
            .map(|(k, l)| {
                k.as_ref().map_or(0.0, |k| {
                    width(k, theme::mono(12.0)) + 12.0 + 4.0 + width(l, theme::regular(12.0)) + 16.0
                })
            })
            .collect();
        let room = rect.width() - if refused > 0 { 170.0 } else { 0.0 };
        let mut skip = 0;
        while skip + 1 < sizes.len() && sizes[skip..].iter().sum::<f32>() - 16.0 > room {
            skip += 1;
        }

        let mut open_settings = false;
        widgets::at(ui, rect, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if refused > 0 {
                let label = match (self.german, refused) {
                    (true, 1) => "1 Hotkey nicht aktiv".to_owned(),
                    (true, n) => format!("{n} Hotkeys nicht aktiv"),
                    (false, 1) => "1 hotkey not active".to_owned(),
                    (false, n) => format!("{n} hotkeys not active"),
                };
                let text = egui::RichText::new(format!("{} {label}", icons::WARNING))
                    .small()
                    .color(p.amber);
                open_settings = ui.link(text).clicked();
                ui.add_space(12.0);
            }
            for (k, label) in pairs.into_iter().skip(skip) {
                if let Some(k) = k {
                    widgets::keycap(ui, &k);
                    ui.label(egui::RichText::new(label).small().color(p.muted));
                    ui.add_space(12.0);
                }
            }
        });
        if open_settings {
            self.set_view(View::Settings);
        }
    }

    fn alerts(&mut self, ui: &mut Ui) {
        let mut shown = false;
        if self.load_failed {
            shown = true;
            let text = self.t(
                "Die Einstellungen konnten nicht gelesen werden. Die alte Datei wurde gesichert, es gelten die Standardwerte.",
                "The settings could not be read. The old file was backed up and defaults are in use.",
            );
            if widgets::alert(
                ui,
                true,
                text,
                Some(self.t("Datenordner öffnen", "Open data folder")),
            ) {
                self.open_data_folder();
                self.load_failed = false;
            }
        }
        if self.save_failed {
            shown = true;
            let text = self.t(
                "Änderungen konnten nicht gespeichert werden. Prüfe, ob der Datenordner beschreibbar ist.",
                "Changes could not be saved. Check that the data folder is writable.",
            );
            if widgets::alert(
                ui,
                true,
                text,
                Some(self.t("Erneut versuchen", "Try again")),
            ) {
                self.save_now();
            }
        }
        if self.running.is_none() && !self.busy() {
            let target = match self.view {
                View::Clicker => Some(None),
                View::Editor(id) => Some(Some(id)),
                View::Macros => self.target.map(Some),
                _ => None,
            };
            let estop = self.blocked(None) == Some(Blocked::EmergencyStop);
            let blocked = match target {
                Some(t) => self.blocked(t).map(|b| (b, t)),
                None => estop.then_some((Blocked::EmergencyStop, None)),
            };
            if let Some((blocked, target)) = blocked {
                // An empty macro already shows its own hint in the editor.
                let quiet = blocked == Blocked::NoActions
                    && target
                        .is_some_and(|id| self.macro_ref(id).is_some_and(|m| m.actions.is_empty()));
                if !quiet {
                    shown = true;
                    let text = self.blocked_text(blocked);
                    let action = match blocked {
                        Blocked::EmergencyStop => Some(self.t("Hotkeys öffnen", "Open hotkeys")),
                        Blocked::NoPositions => Some(self.t("Position wählen", "Pick position")),
                        Blocked::NoKey => Some(self.t("Taste wählen", "Choose key")),
                        Blocked::NoActions => None,
                        Blocked::Incomplete { .. } => Some(self.t("Erste anzeigen", "Show first")),
                    };
                    let error = blocked == Blocked::EmergencyStop;
                    if widgets::alert(ui, error, &text, action) {
                        let ctx = ui.ctx().clone();
                        match blocked {
                            Blocked::EmergencyStop => self.set_view(View::Settings),
                            Blocked::NoPositions => self.start_pick(&ctx, PickTarget::NewPosition),
                            Blocked::NoKey => self.start_key_capture(&ctx, KeyField::ClickerKey),
                            Blocked::Incomplete { first, .. } => {
                                if let Some(id) = target {
                                    self.set_view(View::Editor(id));
                                    self.editor.selection.set(first, 1);
                                    self.editor.expanded = Some(first);
                                    self.editor.scroll_to = Some(first);
                                }
                            }
                            Blocked::NoActions => {}
                        }
                    }
                }
            }
        }
        if shown {
            ui.add_space(4.0);
        }
    }

    fn toast_area(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        let now = Instant::now();
        if now >= toast.until {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(toast.until - now);
        let age = toast.born.elapsed().as_secs_f32();
        let animate = ctx.global_style().animation_time > 0.0;
        let t = if animate {
            egui::emath::easing::cubic_out((age / 0.18).min(1.0))
        } else {
            1.0
        };
        if t < 1.0 {
            ctx.request_repaint();
        }
        let (text, can_undo) = (toast.text.clone(), toast.undo.is_some());
        let mut undo = false;
        egui::Area::new(Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -40.0 + 8.0 * (1.0 - t)))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(t);
                let p = palette(ui);
                egui::Frame::new()
                    .fill(p.overlay)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .shadow(ui.visuals().popup_shadow)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_max_width(376.0);
                        ui.horizontal(|ui| {
                            ui.label(text);
                            if can_undo {
                                ui.add_space(8.0);
                                undo = ui
                                    .link(
                                        egui::RichText::new(self.t("Rückgängig", "Undo"))
                                            .font(theme::semibold(13.0)),
                                    )
                                    .clicked();
                            }
                        });
                    });
            });
        if undo
            && !self.busy()
            && let Some(undo) = self.toast.take().and_then(|t| t.undo)
        {
            self.apply_undo(undo);
        }
    }
}

/// `00:02:05`
pub fn clock(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// Thousands separators.
fn group(n: u64, german: bool) -> String {
    let digits = n.to_string();
    let separator = if german { '.' } else { ',' };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// `250 ms`, `4,2 s`, `02:05`
pub fn duration(ms: u64, german: bool) -> String {
    let decimal = |v: f64, unit: &str| {
        let mut s = format!("{v:.1}");
        if s.ends_with(".0") {
            s.truncate(s.len() - 2);
        }
        if german {
            s = s.replace('.', ",");
        }
        format!("{s} {unit}")
    };
    match ms {
        0..1000 => format!("{ms} ms"),
        1000..60_000 => decimal(ms as f64 / 1000.0, "s"),
        60_000..3_600_000 => format!("{:02}:{:02}", ms / 60_000, ms / 1000 % 60),
        _ => clock(ms / 1000),
    }
}
