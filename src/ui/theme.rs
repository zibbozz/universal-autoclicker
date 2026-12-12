//! Color tokens, fonts and the egui style. See docs/ui-design.md, sections 5 and 6.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke,
    TextStyle, Theme, Visuals,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_2: Color32,
    pub surface_3: Color32,
    pub overlay: Color32,
    pub input_bg: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub disabled: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_fg: Color32,
    pub accent_tint: Color32,
    pub red: Color32,
    pub red_tint: Color32,
    pub amber: Color32,
    pub amber_tint: Color32,
    pub inverse_bg: Color32,
    pub inverse_fg: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const DARK: Palette = Palette {
    bg: rgb(0x15181B),
    surface: rgb(0x1C2024),
    surface_2: rgb(0x252A2F),
    surface_3: rgb(0x2F353B),
    overlay: rgb(0x2A3036),
    input_bg: rgb(0x252A2F),
    border: rgb(0x343B42),
    border_strong: rgb(0x6B7680),
    text: rgb(0xE8EBED),
    muted: rgb(0xA3ADB6),
    disabled: rgb(0x6C7781),
    accent: rgb(0x5FD38D),
    accent_hover: rgb(0x74DC9C),
    accent_fg: rgb(0x06210F),
    accent_tint: rgb(0x273D35),
    red: rgb(0xFF6F66),
    red_tint: rgb(0x402D2F),
    amber: rgb(0xF0B849),
    amber_tint: rgb(0x3E382A),
    inverse_bg: rgb(0xE8EBED),
    inverse_fg: rgb(0x15181B),
};

pub const LIGHT: Palette = Palette {
    bg: rgb(0xF3F5F6),
    surface: rgb(0xFFFFFF),
    surface_2: rgb(0xE9EDEF),
    surface_3: rgb(0xDDE2E6),
    overlay: rgb(0xFFFFFF),
    input_bg: rgb(0xFFFFFF),
    border: rgb(0xD5DBDF),
    border_strong: rgb(0x7C8791),
    text: rgb(0x171B1F),
    muted: rgb(0x55606A),
    disabled: rgb(0x808B95),
    accent: rgb(0x12733F),
    accent_hover: rgb(0x0E6637),
    accent_fg: rgb(0xFFFFFF),
    accent_tint: rgb(0xDEEBE4),
    red: rgb(0xB92B26),
    red_tint: rgb(0xF5E1E1),
    amber: rgb(0x8A5A00),
    amber_tint: rgb(0xEFE8DB),
    inverse_bg: rgb(0x171B1F),
    inverse_fg: rgb(0xFFFFFF),
};

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono_medium".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    macro_rules! font {
        ($name:literal, $file:literal) => {
            fonts.font_data.insert(
                $name.into(),
                Arc::new(FontData::from_static(include_bytes!(concat!(
                    "../../assets/fonts/",
                    $file
                )))),
            );
        };
    }
    font!("sans", "IBMPlexSans-Regular.ttf");
    font!("sans_semibold", "IBMPlexSans-SemiBold.ttf");
    font!("mono", "IBMPlexMono-Regular.ttf");
    font!("mono_medium", "IBMPlexMono-Medium.ttf");

    let proportional = fonts.families[&FontFamily::Proportional].clone();
    let monospace = fonts.families[&FontFamily::Monospace].clone();
    let with = |first: &str, rest: &[String]| {
        let mut list = vec![first.to_owned()];
        list.extend(rest.iter().cloned());
        list
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with("sans", &proportional));
    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        with("sans_semibold", &proportional),
    );
    let mut mono_list = with("mono", &monospace);
    mono_list.push("phosphor".to_owned());
    fonts.families.insert(FontFamily::Monospace, mono_list);
    let mut medium = with("mono_medium", &monospace);
    medium.push("phosphor".to_owned());
    fonts
        .families
        .insert(FontFamily::Name("mono_medium".into()), medium);
    ctx.set_fonts(fonts);

    for (theme, p) in [(Theme::Dark, DARK), (Theme::Light, LIGHT)] {
        ctx.set_visuals_of(theme, visuals(theme, p));
    }
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, regular(12.0)),
            (TextStyle::Body, regular(13.0)),
            (TextStyle::Button, semibold(13.0)),
            (TextStyle::Heading, semibold(16.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.interact_size = egui::vec2(28.0, 28.0);
        style.spacing.button_padding = egui::vec2(12.0, 4.0);
        style.spacing.icon_width = 18.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.dormant_handle_opacity = 0.0;
        style.spacing.scroll.active_handle_opacity = 0.2;
        style.spacing.scroll.interact_handle_opacity = 0.45;
        style.interaction.selectable_labels = false;
    });
}

fn visuals(theme: Theme, p: Palette) -> Visuals {
    let dark = theme == Theme::Dark;
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let radius = CornerRadius::same(6);
    v.panel_fill = p.bg;
    v.window_fill = p.overlay;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.input_bg;
    v.text_edit_bg_color = Some(p.input_bg);
    v.faint_bg_color = p.surface_2;
    v.warn_fg_color = p.amber;
    v.error_fg_color = p.red;
    v.weak_text_color = Some(p.muted);
    v.selection.bg_fill = p.accent_tint;
    v.selection.stroke = Stroke::new(2.0, p.accent);
    v.hyperlink_color = p.accent;
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(8);
    let shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 102 } else { 36 }),
    };
    v.popup_shadow = shadow;
    v.window_shadow = shadow;

    let button = if dark { p.surface_2 } else { p.surface };
    let states = [
        (&mut v.widgets.noninteractive, p.surface, p.border),
        (&mut v.widgets.inactive, button, p.border_strong),
        (&mut v.widgets.hovered, p.surface_3, p.muted),
        (&mut v.widgets.active, p.surface_3, p.accent),
        (&mut v.widgets.open, p.surface_3, p.border_strong),
    ];
    for (widget, fill, stroke) in states {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, stroke);
        widget.fg_stroke = Stroke::new(1.0, p.text);
        widget.corner_radius = radius;
        widget.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    // Checkbox boxes are filled with bg_fill.
    v.widgets.inactive.bg_fill = p.input_bg;
    v
}

/// Blends two opaque colors.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}
