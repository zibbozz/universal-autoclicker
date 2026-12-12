// The app and tray icon, drawn in code. Also `include!`d by build.rs for the .exe icon,
// so this file must not use anything outside std.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Run,
    Record,
    Warn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Graphite tile, for the window and the executable.
    App,
    /// Bare white glyph for a dark taskbar.
    TrayOnDark,
    /// Bare dark glyph for a light taskbar.
    TrayOnLight,
}

type P = (f32, f32);

const ARROW: [P; 7] = [
    (11.5, 9.5),
    (11.5, 27.0),
    (16.0, 23.0),
    (19.0, 29.5),
    (23.0, 27.7),
    (20.0, 21.5),
    (26.0, 21.5),
];

fn in_polygon(p: P, polygon: &[P]) -> bool {
    let mut inside = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let (a, b) = (polygon[i], polygon[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Two short arcs up and left of the pointer tip.
fn in_arcs(p: P) -> bool {
    let (dx, dy) = (p.0 - ARROW[0].0, p.1 - ARROW[0].1);
    let radius = (dx * dx + dy * dy).sqrt();
    let angle = dy.atan2(dx).to_degrees();
    let angle = if angle < 0.0 { angle + 360.0 } else { angle };
    (160.0..=290.0).contains(&angle)
        && ((4.2..=6.4).contains(&radius) || (8.2..=10.4).contains(&radius))
}

fn in_tile(p: P) -> bool {
    const R: f32 = 7.0;
    let cx = p.0.clamp(R, 32.0 - R);
    let cy = p.1.clamp(R, 32.0 - R);
    (p.0 - cx).powi(2) + (p.1 - cy).powi(2) <= R * R
}

/// Color at a point of the 32 × 32 design grid; `None` is transparent.
fn sample(p: P, style: Style, mark: Mark) -> Option<[u8; 3]> {
    if mark != Mark::None {
        let (dx, dy) = (p.0 - 24.0, p.1 - 24.0);
        let inside = match mark {
            Mark::Run => in_polygon((p.0, p.1), &[(18.0, 16.5), (31.5, 24.0), (18.0, 31.5)]),
            Mark::Record => dx * dx + dy * dy <= 49.0,
            Mark::Warn => {
                dx.abs() <= 2.2 && ((-8.0..=2.5).contains(&dy) || (4.0..=8.0).contains(&dy))
            }
            Mark::None => false,
        };
        if inside {
            return Some(match mark {
                Mark::Run => [0x5F, 0xD3, 0x8D],
                Mark::Record => [0xFF, 0x6F, 0x66],
                _ => [0xF0, 0xB8, 0x49],
            });
        }
        // Keep a gap around the mark.
        if dx * dx + dy * dy <= 90.0 {
            return (style == Style::App && in_tile(p)).then_some([0x1C, 0x20, 0x24]);
        }
    }
    let glyph = match style {
        Style::TrayOnLight => [0x17, 0x1B, 0x1F],
        _ => [0xFF, 0xFF, 0xFF],
    };
    if in_polygon(p, &ARROW) {
        return Some(glyph);
    }
    if in_arcs(p) {
        return Some(if style == Style::App {
            [0x5F, 0xD3, 0x8D]
        } else {
            glyph
        });
    }
    (style == Style::App && in_tile(p)).then_some([0x1C, 0x20, 0x24])
}

/// Square RGBA image of the given size, antialiased by supersampling.
pub fn render(size: u32, style: Style, mark: Mark) -> Vec<u8> {
    const N: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let scale = 32.0 / size as f32;
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0u32; 3];
            let mut hits = 0;
            for sy in 0..N {
                for sx in 0..N {
                    let p = (
                        (x as f32 + (sx as f32 + 0.5) / N as f32) * scale,
                        (y as f32 + (sy as f32 + 0.5) / N as f32) * scale,
                    );
                    if let Some(color) = sample(p, style, mark) {
                        hits += 1;
                        for i in 0..3 {
                            sum[i] += u32::from(color[i]);
                        }
                    }
                }
            }
            for channel in sum {
                out.push(channel.checked_div(hits).unwrap_or(0) as u8);
            }
            out.push((hits * 255 / (N * N)) as u8);
        }
    }
    out
}
