//! Turns raw input events into a macro action list.

use std::time::Duration;

use crate::model::{Action, ActionKind, KeyStroke, MouseButton, Point, PressMode};

/// Presses released faster than this become a single click action.
const CLICK_MAX_HOLD: Duration = Duration::from_millis(350);
/// Waits shorter than this are not worth a list entry.
const MIN_WAIT: Duration = Duration::from_millis(10);
/// Mouse path samples are at least this far apart.
const MIN_MOVE_GAP: Duration = Duration::from_millis(16);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RawKind {
    Button {
        button: MouseButton,
        down: bool,
        pos: Point,
    },
    /// `key` carries no modifier flags; modifiers arrive as their own events.
    Key {
        key: KeyStroke,
        down: bool,
    },
    Move {
        pos: Point,
    },
    Scroll {
        vertical: i32,
        horizontal: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawEvent {
    /// Time since the recording started.
    pub at: Duration,
    pub kind: RawKind,
}

fn same_press(a: RawKind, b: RawKind) -> bool {
    match (a, b) {
        (RawKind::Button { button: a, .. }, RawKind::Button { button: b, .. }) => a == b,
        (RawKind::Key { key: a, .. }, RawKind::Key { key: b, .. }) => a.vk == b.vk,
        _ => false,
    }
}

fn is_down(kind: RawKind) -> Option<bool> {
    match kind {
        RawKind::Button { down, .. } | RawKind::Key { down, .. } => Some(down),
        _ => None,
    }
}

/// Drops auto-repeats, releases without a press and presses never released.
/// The latter are left over from the hotkeys that start and stop recording.
fn balanced(events: &[RawEvent]) -> Vec<RawEvent> {
    let mut keep = vec![false; events.len()];
    let mut open: Vec<usize> = Vec::new();
    for (i, event) in events.iter().enumerate() {
        let Some(down) = is_down(event.kind) else {
            keep[i] = true;
            continue;
        };
        let held = open
            .iter()
            .position(|&o| same_press(events[o].kind, event.kind));
        match (down, held) {
            (true, None) => open.push(i),
            (false, Some(slot)) => {
                keep[open.remove(slot)] = true;
                keep[i] = true;
            }
            _ => {}
        }
    }
    events
        .iter()
        .zip(keep)
        .filter_map(|(e, keep)| keep.then_some(*e))
        .collect()
}

pub fn to_actions(events: &[RawEvent]) -> Vec<Action> {
    let events = balanced(events);
    let mut actions = Vec::new();
    // Time of the last event turned into an action.
    let mut last: Option<Duration> = None;
    let mut consumed = vec![false; events.len()];

    for i in 0..events.len() {
        if consumed[i] {
            continue;
        }
        let event = events[i];
        if matches!(event.kind, RawKind::Move { .. })
            && last.is_some_and(|l| event.at.saturating_sub(l) < MIN_MOVE_GAP)
        {
            continue;
        }
        let gap = last.map_or(Duration::ZERO, |l| event.at.saturating_sub(l));
        let mut end = event.at;

        // A press directly followed by its release (moves aside) is a click.
        let release = (is_down(event.kind) == Some(true))
            .then(|| {
                (i + 1..events.len())
                    .find(|&j| !matches!(events[j].kind, RawKind::Move { .. }))
                    .filter(|&j| {
                        same_press(event.kind, events[j].kind)
                            && is_down(events[j].kind) == Some(false)
                            && events[j].at.saturating_sub(event.at) <= CLICK_MAX_HOLD
                            && same_spot(event.kind, events[j].kind)
                    })
            })
            .flatten();
        if let Some(j) = release {
            consumed[i + 1..=j].fill(true);
            end = events[j].at;
        }

        let press_mode = |down: bool| match (release.is_some(), down) {
            (true, _) => PressMode::Click,
            (false, true) => PressMode::Down,
            (false, false) => PressMode::Up,
        };
        let kind = match event.kind {
            RawKind::Button { button, down, pos } => ActionKind::Click {
                button,
                mode: press_mode(down),
                pos: Some(pos),
            },
            RawKind::Key { key, down } => ActionKind::Key {
                key,
                mode: press_mode(down),
            },
            RawKind::Move { pos } => ActionKind::Move {
                to: pos,
                duration_ms: gap.as_millis() as u64,
            },
            RawKind::Scroll {
                vertical,
                horizontal,
            } => ActionKind::Scroll {
                vertical,
                horizontal,
            },
        };
        // A move already spends its gap gliding.
        if gap >= MIN_WAIT && !matches!(kind, ActionKind::Move { .. }) {
            actions.push(Action::new(ActionKind::Wait {
                ms: gap.as_millis() as u64,
                jitter_ms: 0,
            }));
        }
        actions.push(Action::new(kind));
        last = Some(end);
    }
    actions
}

/// A drag is not a click.
fn same_spot(a: RawKind, b: RawKind) -> bool {
    match (a, b) {
        (RawKind::Button { pos: a, .. }, RawKind::Button { pos: b, .. }) => {
            (a.x - b.x).abs() <= 4 && (a.y - b.y).abs() <= 4
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(ms: u64, kind: RawKind) -> RawEvent {
        RawEvent {
            at: Duration::from_millis(ms),
            kind,
        }
    }
    fn key(vk: u16, down: bool) -> RawKind {
        RawKind::Key {
            key: KeyStroke {
                vk,
                ..KeyStroke::default()
            },
            down,
        }
    }
    fn button(down: bool, x: i32) -> RawKind {
        RawKind::Button {
            button: MouseButton::Left,
            down,
            pos: Point { x, y: 0 },
        }
    }
    fn summary(actions: &[Action]) -> Vec<String> {
        actions
            .iter()
            .map(|a| match &a.kind {
                ActionKind::Click { mode, pos, .. } => {
                    format!("click {mode:?} {}", pos.unwrap().x)
                }
                ActionKind::Key { key, mode } => format!("key {} {mode:?}", key.vk),
                ActionKind::Wait { ms, .. } => format!("wait {ms}"),
                ActionKind::Move { to, duration_ms } => format!("move {} {duration_ms}", to.x),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn collapses_quick_presses_and_inserts_waits() {
        let events = [
            ev(1000, button(true, 10)),
            ev(1080, button(false, 10)),
            ev(1580, key(65, true)),
            ev(1600, key(65, true)), // auto-repeat
            ev(1650, key(65, false)),
        ];
        assert_eq!(
            summary(&to_actions(&events)),
            ["click Click 10", "wait 500", "key 65 Click"]
        );
    }

    #[test]
    fn keeps_chords_and_drags_as_down_and_up() {
        let events = [
            ev(0, key(160, true)),
            ev(50, key(65, true)),
            ev(90, key(65, false)),
            ev(120, key(160, false)),
            ev(200, button(true, 0)),
            ev(300, button(false, 90)),
        ];
        assert_eq!(
            summary(&to_actions(&events)),
            [
                "key 160 Down",
                "wait 50",
                "key 65 Click",
                "wait 30",
                "key 160 Up",
                "wait 80",
                "click Down 0",
                "wait 100",
                "click Up 90",
            ]
        );
    }

    #[test]
    fn drops_unmatched_hotkey_leftovers() {
        let events = [
            ev(0, key(120, false)),
            ev(10, button(true, 1)),
            ev(20, button(false, 1)),
            ev(500, key(162, true)),
        ];
        assert_eq!(summary(&to_actions(&events)), ["click Click 1"]);
    }

    #[test]
    fn samples_the_mouse_path() {
        let m = |x| RawKind::Move {
            pos: Point { x, y: 0 },
        };
        let events = [ev(0, m(1)), ev(5, m(2)), ev(40, m(3))];
        assert_eq!(summary(&to_actions(&events)), ["move 1 0", "move 3 40"]);
    }
}
