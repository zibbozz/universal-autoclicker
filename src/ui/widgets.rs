//! Small custom widgets built on the theme tokens.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Id, Key, Layout, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, emath::easing, pos2, vec2,
};

use super::theme::{self, palette};

pub const LABEL_WIDTH: f32 = 112.0;

/// Seconds for an animation, zero when motion is reduced.
pub fn anim(ui: &Ui, seconds: f32) -> f32 {
    if ui.style().animation_time == 0.0 {
        0.0
    } else {
        seconds
    }
}

pub fn form_row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    form_row_width(ui, LABEL_WIDTH, label, add)
}

pub fn form_row_width<R>(
    ui: &mut Ui,
    width: f32,
    label: &str,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        let p = palette(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            label,
            theme::regular(13.0),
            p.muted,
        );
        add(ui)
    })
    .inner
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(16.0);
    ui.label(egui::RichText::new(title).font(theme::semibold(13.0)));
}

pub fn hint(ui: &mut Ui, text: &str) {
    let color = palette(ui).muted;
    ui.label(egui::RichText::new(text).small().color(color));
}

fn focus_ring(ui: &Ui, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            CornerRadius::same(7),
            Stroke::new(2.0, palette(ui).accent),
            StrokeKind::Outside,
        );
    }
}

pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tooltip));
    if response.hovered() && ui.is_enabled() {
        ui.painter().rect_filled(rect, 6.0, p.surface_2);
    }
    let color = if ui.is_enabled() { p.text } else { p.disabled };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        theme::regular(16.0),
        color,
    );
    focus_ring(ui, &response);
    response.on_hover_text(tooltip)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Transport {
    Start,
    Stop,
}

/// The one primary action. Same size in every state so nothing jumps.
pub fn transport_button(ui: &mut Ui, rect: Rect, kind: Transport, label: &str) -> Response {
    let p = palette(ui);
    let response = ui.interact(rect, Id::unique("transport"), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let hover = ui.ctx().animate_bool_with_time(
        Id::unique("transport_kind"),
        kind == Transport::Stop,
        anim(ui, 0.12),
    );
    let (start, stop) = if response.hovered() {
        (p.accent_hover, theme::mix(p.inverse_bg, p.accent, 0.15))
    } else {
        (p.accent, p.inverse_bg)
    };
    let (fill, text) = if !ui.is_enabled() {
        (p.surface_3, p.disabled)
    } else if kind == Transport::Start {
        (theme::mix(start, stop, hover), p.accent_fg)
    } else {
        (theme::mix(start, stop, hover), p.inverse_fg)
    };
    ui.painter().rect_filled(rect, 6.0, fill);

    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::semibold(13.0), text);
    let width = 14.0 + 8.0 + galley.size().x;
    let left = rect.center().x - width / 2.0;
    let center = pos2(left + 7.0, rect.center().y);
    if kind == Transport::Start {
        // Shifted right by 1 px so the triangle looks centred.
        let c = center + vec2(1.0, 0.0);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                c + vec2(-5.0, -6.0),
                c + vec2(6.0, 0.0),
                c + vec2(-5.0, 6.0),
            ],
            text,
            Stroke::NONE,
        ));
    } else {
        ui.painter()
            .rect_filled(Rect::from_center_size(center, vec2(11.0, 11.0)), 2.0, text);
    }
    let text_pos = pos2(left + 22.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(text_pos, galley, text);
    focus_ring(ui, &response);
    response
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Secondary {
    Pause,
    Stop,
}

/// The square button beside the transport button.
pub fn secondary_button(ui: &mut Ui, rect: Rect, kind: Secondary, label: &str) -> Response {
    let p = palette(ui);
    let response = ui.interact(rect, Id::unique("secondary"), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let fill = if response.hovered() {
        p.surface_3
    } else {
        p.surface
    };
    ui.painter().rect(
        rect,
        6.0,
        fill,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let center = rect.center();
    match kind {
        Secondary::Pause => {
            for dx in [-3.5, 3.5] {
                let bar = Rect::from_center_size(center + vec2(dx, 0.0), vec2(4.0, 12.0));
                ui.painter().rect_filled(bar, 1.0, p.text);
            }
        }
        Secondary::Stop => {
            let square = Rect::from_center_size(center, vec2(11.0, 11.0));
            ui.painter().rect_filled(square, 2.0, p.text);
        }
    }
    focus_ring(ui, &response);
    response.on_hover_text(label)
}

/// Two or three exclusive options with a sliding highlight.
pub fn segmented(ui: &mut Ui, id: &str, labels: &[&str], selected: &mut usize) -> bool {
    let p = palette(ui);
    let font = theme::semibold(13.0);
    let widths: Vec<f32> = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap((*l).to_owned(), font.clone(), p.text)
                .size()
                .x
                + 24.0
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(total, 28.0), Sense::click());
    ui.painter().rect_filled(rect, 6.0, p.surface_2);

    let mut changed = false;
    if response.clicked()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let mut x = rect.left() + 2.0;
        for (i, width) in widths.iter().enumerate() {
            if pointer.x >= x && pointer.x < x + width && *selected != i {
                *selected = i;
                changed = true;
            }
            x += width;
        }
        response.request_focus();
    }
    if response.has_focus() {
        let (left, right) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
            )
        });
        if left && *selected > 0 {
            *selected -= 1;
            changed = true;
        }
        if right && *selected + 1 < labels.len() {
            *selected += 1;
            changed = true;
        }
    }

    let offset: f32 = widths[..*selected].iter().sum();
    let time = anim(ui, 0.15);
    let slide = |part: &str, value: f32| {
        ui.ctx()
            .animate_value_with_time(Id::unique((id, part)), value, time)
    };
    let x = slide("x", offset);
    let w = slide("w", widths[*selected]);
    let thumb = Rect::from_min_size(pos2(rect.left() + 2.0 + x, rect.top() + 2.0), vec2(w, 24.0));
    let thumb_fill = if ui.visuals().dark_mode {
        p.surface_3
    } else {
        p.surface
    };
    ui.painter().rect(
        thumb,
        5.0,
        thumb_fill,
        Stroke::new(1.0, p.border_strong),
        StrokeKind::Inside,
    );

    let mut x = rect.left() + 2.0;
    for (i, label) in labels.iter().enumerate() {
        let active = i == *selected;
        ui.painter().text(
            pos2(x + widths[i] / 2.0, rect.center().y),
            Align2::CENTER_CENTER,
            label,
            if active {
                font.clone()
            } else {
                theme::regular(13.0)
            },
            match (ui.is_enabled(), active) {
                (false, _) => p.disabled,
                (true, true) => p.text,
                (true, false) => p.muted,
            },
        );
        x += widths[i];
    }
    focus_ring(ui, &response);
    if changed {
        response.mark_changed();
    }
    changed
}

pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let p = palette(ui);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, label)
    });
    if response.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time_and_easing(
        response.id,
        *on,
        anim(ui, 0.12),
        easing::cubic_out,
    );
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        label,
        theme::regular(13.0),
        p.text,
    );
    let track = Rect::from_min_size(
        pos2(rect.right() - 36.0, rect.center().y - 10.0),
        vec2(36.0, 20.0),
    );
    ui.painter().rect(
        track,
        10.0,
        theme::mix(p.bg, p.accent, t),
        Stroke::new(1.0, theme::mix(p.border_strong, p.accent, t)),
        StrokeKind::Inside,
    );
    ui.painter().circle_filled(
        pos2(
            egui::lerp(track.left() + 10.0..=track.right() - 10.0, t),
            track.center().y,
        ),
        7.0,
        theme::mix(p.border_strong, p.accent_fg, t),
    );
    focus_ring(ui, &response);
    response.clicked()
}

pub fn keycap(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::mono(12.0), p.text);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 12.0, 20.0), Sense::hover());
    ui.painter().rect(
        rect,
        4.0,
        p.surface_3,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let pos = rect.center() - galley.size() / 2.0;
    ui.painter().galley(pos, galley, p.text);
    response
}

/// A typed integer field. Commits on focus loss; arrows step by 1 or 10.
pub fn number(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut i64,
    min: i64,
    max: i64,
    width: f32,
) -> bool {
    let id = Id::unique(("number", id));
    let focused = ui.memory(|m| m.has_focus(id));
    let mut text = if focused {
        ui.data_mut(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| value.to_string())
    } else {
        value.to_string()
    };
    let response = ui.add_sized(
        [width, 28.0],
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .font(theme::mono(13.0))
            .align(Align2::RIGHT_CENTER)
            .char_limit(11),
    );
    let before = *value;
    if response.has_focus() {
        let (up, down, shift) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.modifiers.shift,
            )
        });
        let step = if shift { 10 } else { 1 };
        if up || down {
            *value = (*value + if up { step } else { -step }).clamp(min, max);
            text = value.to_string();
        }
    }
    if response.changed()
        && let Ok(typed) = text.trim().parse::<i64>()
        && (min..=max).contains(&typed)
    {
        *value = typed;
    }
    if response.lost_focus()
        && let Ok(typed) = text.trim().parse::<i64>()
    {
        *value = typed.clamp(min, max);
    }
    ui.data_mut(|d| d.insert_temp(id, text));
    *value != before
}

pub fn number_u64(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut u64,
    min: u64,
    max: u64,
    width: f32,
) -> bool {
    let mut v = i64::try_from(*value).unwrap_or(i64::MAX);
    let changed = number(ui, id, &mut v, min as i64, max as i64, width);
    if changed {
        *value = v as u64;
    }
    changed
}

pub fn number_i32(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut i32,
    width: f32,
) -> bool {
    let mut v = i64::from(*value);
    let changed = number(ui, id, &mut v, -100_000, 100_000, width);
    if changed {
        *value = v as i32;
    }
    changed
}

pub fn dropdown(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    labels: &[&str],
    selected: &mut usize,
) -> bool {
    let before = *selected;
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(labels[*selected])
        .show_ui(ui, |ui| {
            for (i, label) in labels.iter().enumerate() {
                ui.selectable_value(selected, i, *label);
            }
        });
    before != *selected
}

/// A tinted bar for a problem that stays until fixed. Returns true if the action was clicked.
pub fn alert(ui: &mut Ui, error: bool, text: &str, action: Option<&str>) -> bool {
    let p = palette(ui);
    let (fill, color, icon) = if error {
        (p.red_tint, p.red, egui_phosphor::regular::WARNING_CIRCLE)
    } else {
        (p.amber_tint, p.amber, egui_phosphor::regular::WARNING)
    };
    let mut clicked = false;
    egui::Frame::new()
        .fill(fill)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.label(egui::RichText::new(icon).size(16.0).color(color));
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(text).color(p.text)).wrap());
                    if let Some(action) = action {
                        clicked = ui
                            .link(egui::RichText::new(action).font(theme::semibold(13.0)))
                            .clicked();
                    }
                });
            });
        });
    clicked
}

/// A warning or error line below a field.
pub fn field_note(ui: &mut Ui, error: bool, text: &str) {
    let p = palette(ui);
    let (color, icon) = if error {
        (p.red, egui_phosphor::regular::WARNING_CIRCLE)
    } else {
        (p.amber, egui_phosphor::regular::WARNING)
    };
    ui.add(
        egui::Label::new(
            egui::RichText::new(format!("{icon} {text}"))
                .small()
                .color(color),
        )
        .wrap(),
    );
}

pub fn empty_state(ui: &mut Ui, icon: &str, title: &str, body: &str, add: impl FnOnce(&mut Ui)) {
    let p = palette(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(32.0);
        ui.label(egui::RichText::new(icon).size(32.0).color(p.muted));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(title).heading());
        ui.set_max_width(320.0);
        ui.add(egui::Label::new(egui::RichText::new(body).color(p.muted)).wrap());
        ui.add_space(8.0);
        add(ui);
    });
}

/// Child ui painted over an explicit rectangle. Unlike `scope_builder` it leaves
/// the parent's cursor alone, so it can sit on top of an already allocated row.
pub fn at<R>(ui: &mut Ui, rect: Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)))
}

pub fn fill_row(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter().rect_filled(rect, CornerRadius::same(4), color);
}
