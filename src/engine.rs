//! Runs the clicker or a macro on a worker thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::model::{
    ActionKind, ClickerConfig, DEFAULT_PRESS_MS, KeyStroke, Limit, MIN_INTERVAL_MS, Macro,
    MouseButton, Point, PressMode, Target,
};
use crate::win::input;
use crate::win::timer::{Sleeper, StopSignal};

/// How often a waiting worker looks for a pause request.
const POLL: Duration = Duration::from_millis(20);

/// Output side of the engine, replaceable in tests.
pub trait Device: Send {
    fn cursor_pos(&self) -> Point;
    fn move_to(&mut self, p: Point);
    fn mouse_button(&mut self, button: MouseButton, down: bool);
    fn key(&mut self, key: KeyStroke, down: bool);
    fn scroll(&mut self, vertical: i32, horizontal: i32);
    fn text(&mut self, text: &str);
    /// True while the user still holds Ctrl, Alt, Shift or Win.
    fn modifiers_down(&self) -> bool {
        false
    }
    /// True while a mouse click would hit our own window.
    fn blocked(&self) -> bool {
        false
    }
    /// True while the user holds this key.
    fn key_held(&self, _vk: u16) -> bool {
        true
    }
}

pub struct SystemDevice;

impl Device for SystemDevice {
    fn cursor_pos(&self) -> Point {
        input::cursor_pos()
    }
    fn move_to(&mut self, p: Point) {
        input::move_to(p);
    }
    fn mouse_button(&mut self, button: MouseButton, down: bool) {
        input::mouse_button(button, down);
    }
    fn key(&mut self, key: KeyStroke, down: bool) {
        input::key(key, down);
    }
    fn scroll(&mut self, vertical: i32, horizontal: i32) {
        input::scroll(vertical, horizontal);
    }
    fn text(&mut self, text: &str) {
        input::text(text);
    }
    fn modifiers_down(&self) -> bool {
        input::any_modifier_down()
    }
    fn blocked(&self) -> bool {
        crate::win::system::cursor_over_own_window()
    }
    fn key_held(&self, vk: u16) -> bool {
        input::is_down(vk)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Clicker(ClickerConfig),
    Macro(Macro),
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Status {
    pub running: bool,
    /// Set while the start delay runs.
    pub starts_at: Option<Instant>,
    pub started: Option<Instant>,
    /// Clicks or key presses performed by the clicker.
    pub clicks: u64,
    /// Index of the macro action being executed.
    pub action: Option<usize>,
    /// When the current action began and how long it is expected to take.
    pub action_started: Option<Instant>,
    pub action_duration: Duration,
    /// Zero-based macro repetition.
    pub iteration: u32,
    /// Index of the clicker position being used.
    pub position: usize,
    /// The clicker waits because the pointer is over our own window.
    pub blocked: bool,
    /// Set while the run is paused. `started` and `action_started` are moved
    /// forward on resume, so elapsed times never include a pause.
    pub paused_at: Option<Instant>,
    /// The run ended because the held key was let go.
    pub released: bool,
}

impl Status {
    /// The current time, standing still during a pause.
    pub fn now(&self) -> Instant {
        self.paused_at.unwrap_or_else(Instant::now)
    }

    /// Run time without pauses.
    pub fn elapsed(&self) -> Duration {
        self.started
            .map_or(Duration::ZERO, |s| self.now().saturating_duration_since(s))
    }
}

type Notify = Arc<dyn Fn() + Send + Sync>;

struct Running {
    stop: Arc<StopSignal>,
    pause: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    thread: JoinHandle<()>,
    job: JobId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobId {
    Clicker,
    Macro(u64),
}

pub struct Engine {
    running: Option<Running>,
    notify: Notify,
}

impl Engine {
    /// `notify` is called from the worker whenever the status changes.
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            running: None,
            notify: Arc::new(notify),
        }
    }

    pub fn start(&mut self, job: Job) {
        self.start_with(job, SystemDevice);
    }

    /// Runs only as long as `key` stays down. The start delay is skipped, as
    /// holding the key already decides when it begins.
    pub fn start_while_held(&mut self, job: Job, key: u16) {
        self.launch(job, SystemDevice, Some(key));
    }

    pub fn start_with(&mut self, job: Job, device: impl Device + 'static) {
        self.launch(job, device, None);
    }

    fn launch(&mut self, job: Job, device: impl Device + 'static, while_held: Option<u16>) {
        self.stop();
        let id = match &job {
            Job::Clicker(_) => JobId::Clicker,
            Job::Macro(m) => JobId::Macro(m.id),
        };
        let stop = Arc::new(StopSignal::new());
        let status = Arc::new(Mutex::new(Status {
            running: true,
            ..Status::default()
        }));
        let pause = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            device: Box::new(device),
            stop: stop.clone(),
            pause: pause.clone(),
            status: status.clone(),
            notify: self.notify.clone(),
            sleeper: Sleeper::new(),
            held_keys: Vec::new(),
            held_buttons: Vec::new(),
            rng: Rng::new(),
            press: Duration::from_millis(DEFAULT_PRESS_MS),
            while_held,
        };
        let thread = std::thread::spawn(move || worker.run(job));
        self.running = Some(Running {
            stop,
            pause,
            status,
            thread,
            job: id,
        });
    }

    /// Holds or continues the run. Held keys and buttons are released meanwhile.
    pub fn set_paused(&mut self, paused: bool) {
        if let Some(running) = &self.running {
            running.pause.store(paused, Ordering::SeqCst);
        }
    }

    /// Stops the worker and waits until it has released every held key and button.
    pub fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.set();
            let _ = running.thread.join();
        }
    }

    pub fn status(&self) -> Status {
        self.running
            .as_ref()
            .map(|r| *r.status.lock().unwrap_or_else(|e| e.into_inner()))
            .unwrap_or_default()
    }

    /// The job that is currently running, if any.
    pub fn active(&self) -> Option<JobId> {
        self.running
            .as_ref()
            .filter(|r| !r.thread.is_finished())
            .map(|r| r.job)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Worker {
    device: Box<dyn Device>,
    stop: Arc<StopSignal>,
    pause: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    notify: Notify,
    sleeper: Sleeper,
    held_keys: Vec<KeyStroke>,
    held_buttons: Vec<MouseButton>,
    rng: Rng,
    /// How long a click or key press stays down.
    press: Duration,
    /// Key that keeps the run alive.
    while_held: Option<u16>,
}

/// `Err` means the run has to end.
type Step = Result<(), ()>;

impl Worker {
    fn run(mut self, job: Job) {
        let _ = match job {
            Job::Clicker(config) => self.clicker(&config),
            Job::Macro(m) => self.play(&m),
        };
        self.release_all();
        let released = self.let_go();
        self.update(|s| {
            s.released = released;
            s.running = false;
            s.starts_at = None;
            s.action = None;
        });
    }

    fn update(&self, change: impl FnOnce(&mut Status)) {
        change(&mut self.status.lock().unwrap_or_else(|e| e.into_inner()));
        (self.notify)();
    }

    fn let_go(&self) -> bool {
        self.while_held
            .is_some_and(|key| !self.device.key_held(key))
    }

    fn sleep(&self, duration: Duration) -> Step {
        // The key is polled here rather than reported by the hotkey, which
        // could get lost and leave the clicker running.
        let end = Instant::now() + duration;
        loop {
            if self.let_go() {
                return Err(());
            }
            let left = end.saturating_duration_since(Instant::now());
            let step = if self.while_held.is_some() {
                left.min(POLL)
            } else {
                left
            };
            if !self.sleeper.sleep(step, &self.stop) {
                return Err(());
            }
            if step == left {
                return Ok(());
            }
        }
    }

    /// Waits for `duration`, not counting pauses, and holds while paused.
    /// Returns how long it was held.
    fn wait(&mut self, duration: Duration) -> Result<Duration, ()> {
        let start = Instant::now();
        let mut held = Duration::ZERO;
        loop {
            if self.stop.is_set() || self.let_go() {
                return Err(());
            }
            if self.pause.load(Ordering::SeqCst) {
                held += self.hold()?;
            }
            let left = duration.saturating_sub(start.elapsed().saturating_sub(held));
            if left.is_zero() {
                return Ok(held);
            }
            self.sleep(left.min(POLL))?;
        }
    }

    /// Releases everything, waits for the resume and presses it again.
    fn hold(&mut self) -> Result<Duration, ()> {
        let since = Instant::now();
        let keys = self.held_keys.clone();
        let buttons = self.held_buttons.clone();
        self.release_all();
        self.update(|s| s.paused_at = Some(since));
        while self.pause.load(Ordering::SeqCst) {
            self.sleep(POLL)?;
        }
        // A resume hotkey's modifiers would combine with the injected input.
        self.wait_for_modifiers()?;
        keys.into_iter().for_each(|k| self.key_down(k));
        if !self.device.blocked() {
            buttons.into_iter().for_each(|b| self.button_down(b));
        }
        let held = since.elapsed();
        self.update(|s| {
            s.paused_at = None;
            s.started = s.started.map(|t| t + held);
            s.action_started = s.action_started.map(|t| t + held);
        });
        Ok(held)
    }

    fn wait_for_modifiers(&self) -> Step {
        for _ in 0..200 {
            if !self.device.modifiers_down() {
                break;
            }
            self.sleep(Duration::from_millis(10))?;
        }
        Ok(())
    }

    fn clicker(&mut self, config: &ClickerConfig) -> Step {
        if config.start_delay_ms > 0 && self.while_held.is_none() {
            let delay = Duration::from_millis(config.start_delay_ms);
            self.update(|s| s.starts_at = Some(Instant::now() + delay));
            self.sleep(delay)?;
        }
        let started = Instant::now();
        self.update(|s| {
            s.starts_at = None;
            s.started = Some(started);
        });
        let mut deadline = match config.limit {
            Limit::Seconds(secs) => started.checked_add(Duration::from_secs(secs)),
            _ => None,
        };
        let interval = config.interval_ms.max(MIN_INTERVAL_MS);
        self.press = Duration::from_millis(config.press_duration_ms());
        // Scheduling against absolute times keeps the rate from drifting.
        let mut next = started;
        let mut clicks = 0u64;
        loop {
            // Also the place to pause when the interval is shorter than a click.
            let held = self.wait(Duration::ZERO)?;
            next += held;
            deadline = deadline.map(|d| d + held);
            if matches!(config.limit, Limit::Count(n) if clicks >= n)
                || deadline.is_some_and(|d| Instant::now() >= d)
            {
                return Ok(());
            }
            let position = if config.use_positions && !config.positions.is_empty() {
                let index = (clicks % config.positions.len() as u64) as usize;
                self.device.move_to(config.positions[index]);
                index
            } else {
                0
            };
            let mode = if config.double {
                PressMode::Double
            } else {
                PressMode::Click
            };
            // Clicking our own window would press Stop or change settings.
            if matches!(config.target, Target::Mouse(_)) && self.device.blocked() {
                self.update(|s| s.blocked = true);
                let held = self.wait(Duration::from_millis(interval.max(50)))?;
                deadline = deadline.map(|d| d + held);
                next = Instant::now();
                continue;
            }
            match config.target {
                Target::Mouse(button) => self.click(button, mode)?,
                Target::Key(key) => self.press(key, mode)?,
            }
            clicks += 1;
            self.update(|s| {
                s.clicks = clicks;
                s.position = position;
                s.blocked = false;
            });
            if matches!(config.limit, Limit::Count(n) if clicks >= n) {
                return Ok(());
            }

            next += Duration::from_millis(self.rng.jitter(interval, config.jitter_ms));
            let now = Instant::now();
            // Do not fire a burst after the machine stalled or slept.
            next = next.max(now);
            let mut wait = next - now;
            if let Some(deadline) = deadline {
                wait = wait.min(deadline.saturating_duration_since(now));
            }
            let held = self.wait(wait)?;
            next += held;
            deadline = deadline.map(|d| d + held);
        }
    }

    fn play(&mut self, m: &Macro) -> Step {
        // The macro hotkey's modifiers would otherwise combine with the injected input.
        self.wait_for_modifiers()?;
        self.update(|s| s.started = Some(Instant::now()));
        if !m.actions.iter().any(|a| a.enabled) {
            return Ok(());
        }
        let speed = f64::from(m.speed.clamp(0.1, 10.0));
        let mut iteration = 0u32;
        while m.repeat == 0 || iteration < m.repeat {
            for (index, action) in m.actions.iter().enumerate() {
                if !action.enabled {
                    continue;
                }
                // Stops or pauses even between actions that never sleep.
                self.wait(Duration::ZERO)?;
                let duration = match action.kind {
                    ActionKind::Wait { ms, jitter_ms } => {
                        scaled(self.rng.jitter(ms, jitter_ms), speed)
                    }
                    ActionKind::Move { duration_ms, .. } => scaled(duration_ms, speed),
                    _ => Duration::ZERO,
                };
                self.update(|s| {
                    s.action = Some(index);
                    s.action_started = Some(Instant::now());
                    s.action_duration = duration;
                    s.iteration = iteration;
                });
                self.execute(&action.kind, duration)?;
            }
            iteration = iteration.saturating_add(1);
            // Keeps an endless macro without any wait from spinning a core.
            self.sleep(Duration::from_millis(1))?;
        }
        Ok(())
    }

    fn execute(&mut self, kind: &ActionKind, duration: Duration) -> Step {
        match kind {
            ActionKind::Click { button, mode, pos } => {
                if let Some(pos) = pos {
                    self.device.move_to(*pos);
                }
                if *mode == PressMode::Up || !self.device.blocked() {
                    self.click(*button, *mode)?;
                }
            }
            ActionKind::Key { key, mode } => self.press(*key, *mode)?,
            ActionKind::Wait { .. } => {
                self.wait(duration)?;
            }
            ActionKind::Move { to, .. } => self.glide(*to, duration)?,
            ActionKind::Scroll {
                vertical,
                horizontal,
            } => self.device.scroll(*vertical, *horizontal),
            ActionKind::Text { text } => self.device.text(text),
        }
        Ok(())
    }

    fn glide(&mut self, to: Point, duration: Duration) -> Step {
        const STEP: Duration = Duration::from_millis(8);
        let from = self.device.cursor_pos();
        let mut start = Instant::now();
        while start.elapsed() < duration {
            let t = start.elapsed().as_secs_f64() / duration.as_secs_f64();
            let lerp = |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * t).round() as i32;
            self.device.move_to(Point {
                x: lerp(from.x, to.x),
                y: lerp(from.y, to.y),
            });
            start += self.wait(STEP.min(duration.saturating_sub(start.elapsed())))?;
        }
        self.device.move_to(to);
        Ok(())
    }

    fn click(&mut self, button: MouseButton, mode: PressMode) -> Step {
        match mode {
            PressMode::Down => self.button_down(button),
            PressMode::Up => self.button_up(button),
            PressMode::Click | PressMode::Double => {
                for n in 0..if mode == PressMode::Double { 2 } else { 1 } {
                    if n > 0 {
                        self.sleep(self.press)?;
                    }
                    self.button_down(button);
                    let held = self.sleep(self.press);
                    self.button_up(button);
                    held?;
                }
            }
        }
        Ok(())
    }

    fn press(&mut self, key: KeyStroke, mode: PressMode) -> Step {
        let mut chord = input::modifiers(key);
        chord.push(KeyStroke {
            ctrl: false,
            shift: false,
            alt: false,
            win: false,
            ..key
        });
        match mode {
            PressMode::Down => chord.into_iter().for_each(|k| self.key_down(k)),
            PressMode::Up => chord.into_iter().rev().for_each(|k| self.key_up(k)),
            PressMode::Click | PressMode::Double => {
                for n in 0..if mode == PressMode::Double { 2 } else { 1 } {
                    if n > 0 {
                        self.sleep(self.press)?;
                    }
                    chord.iter().for_each(|k| self.key_down(*k));
                    let held = self.sleep(self.press);
                    chord.iter().rev().for_each(|k| self.key_up(*k));
                    held?;
                }
            }
        }
        Ok(())
    }

    fn button_down(&mut self, button: MouseButton) {
        self.device.mouse_button(button, true);
        self.held_buttons.push(button);
    }

    fn button_up(&mut self, button: MouseButton) {
        self.device.mouse_button(button, false);
        self.held_buttons.retain(|b| *b != button);
    }

    fn key_down(&mut self, key: KeyStroke) {
        self.device.key(key, true);
        self.held_keys.push(key);
    }

    fn key_up(&mut self, key: KeyStroke) {
        self.device.key(key, false);
        self.held_keys.retain(|k| k.vk != key.vk);
    }

    /// Nothing may stay pressed after a stop.
    fn release_all(&mut self) {
        while let Some(button) = self.held_buttons.last().copied() {
            self.button_up(button);
        }
        while let Some(key) = self.held_keys.last().copied() {
            self.key_up(key);
        }
    }
}

fn scaled(ms: u64, speed: f64) -> Duration {
    Duration::from_secs_f64(ms as f64 / 1000.0 / speed)
}

/// xorshift64*; good enough for timing jitter.
struct Rng(u64);

impl Rng {
    fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in `base ± jitter`, never below zero.
    fn jitter(&mut self, base: u64, jitter: u64) -> u64 {
        if jitter == 0 {
            return base;
        }
        let low = base.saturating_sub(jitter);
        let span = base.saturating_add(jitter) - low;
        low + self.next() % span.saturating_add(1).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Action;

    #[derive(Clone, Default)]
    struct Recording(Arc<Mutex<Vec<String>>>, Arc<AtomicBool>);

    impl Recording {
        fn log(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
        fn push(&self, s: String) {
            self.0.lock().unwrap().push(s);
        }
    }

    impl Device for Recording {
        fn cursor_pos(&self) -> Point {
            Point { x: 0, y: 0 }
        }
        fn move_to(&mut self, p: Point) {
            self.push(format!("move {} {}", p.x, p.y));
        }
        fn mouse_button(&mut self, button: MouseButton, down: bool) {
            self.push(format!("{button:?} {down}"));
        }
        fn key(&mut self, key: KeyStroke, down: bool) {
            self.push(format!("key {} {down}", key.vk));
        }
        fn scroll(&mut self, v: i32, h: i32) {
            self.push(format!("scroll {v} {h}"));
        }
        fn text(&mut self, text: &str) {
            self.push(format!("text {text}"));
        }
        fn key_held(&self, _vk: u16) -> bool {
            !self.1.load(Ordering::SeqCst)
        }
    }

    fn wait_until_done(engine: &Engine) {
        let start = Instant::now();
        while engine.active().is_some() {
            assert!(start.elapsed() < Duration::from_secs(10), "engine hangs");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn letting_go_of_the_key_ends_a_held_run() {
        let device = Recording::default();
        let mut engine = Engine::new(|| {});
        let config = ClickerConfig {
            interval_ms: 5,
            // Skipped for held runs.
            start_delay_ms: 60_000,
            ..ClickerConfig::default()
        };
        engine.launch(Job::Clicker(config), device.clone(), Some(117));
        std::thread::sleep(Duration::from_millis(100));
        assert!(engine.status().clicks > 0);
        device.1.store(true, Ordering::SeqCst);
        wait_until_done(&engine);
        assert!(engine.status().released);
        let log = device.log();
        assert_eq!(log.len() % 2, 0, "a button stayed down");
    }

    #[test]
    fn a_held_run_also_ends_in_a_long_interval_and_while_paused() {
        for pause in [false, true] {
            let device = Recording::default();
            let mut engine = Engine::new(|| {});
            let config = ClickerConfig {
                interval_ms: 60_000,
                ..ClickerConfig::default()
            };
            engine.launch(Job::Clicker(config), device.clone(), Some(117));
            std::thread::sleep(Duration::from_millis(50));
            engine.set_paused(pause);
            std::thread::sleep(Duration::from_millis(50));
            device.1.store(true, Ordering::SeqCst);
            wait_until_done(&engine);
            assert_eq!(engine.status().clicks, 1);
        }
    }

    #[test]
    fn clicker_honours_count_limit_and_cycles_positions() {
        let device = Recording::default();
        let mut engine = Engine::new(|| {});
        let config = ClickerConfig {
            interval_ms: 1,
            use_positions: true,
            positions: vec![Point { x: -5, y: 1 }, Point { x: 2, y: 3 }],
            limit: Limit::Count(3),
            ..ClickerConfig::default()
        };
        engine.start_with(Job::Clicker(config), device.clone());
        wait_until_done(&engine);
        assert_eq!(engine.status().clicks, 3);
        assert_eq!(
            device.log(),
            [
                "move -5 1",
                "Left true",
                "Left false",
                "move 2 3",
                "Left true",
                "Left false",
                "move -5 1",
                "Left true",
                "Left false",
            ]
        );
    }

    #[test]
    fn macro_skips_disabled_actions_and_repeats() {
        let device = Recording::default();
        let mut engine = Engine::new(|| {});
        let mut disabled = Action::new(ActionKind::Text { text: "no".into() });
        disabled.enabled = false;
        let m = Macro {
            actions: vec![
                disabled,
                Action::new(ActionKind::Text { text: "a".into() }),
                Action::new(ActionKind::Scroll {
                    vertical: -1,
                    horizontal: 0,
                }),
            ],
            repeat: 2,
            ..Macro::default()
        };
        engine.start_with(Job::Macro(m), device.clone());
        wait_until_done(&engine);
        assert_eq!(
            device.log(),
            ["text a", "scroll -1 0", "text a", "scroll -1 0"]
        );
    }

    #[test]
    fn stop_releases_everything_held() {
        let device = Recording::default();
        let mut engine = Engine::new(|| {});
        let key = KeyStroke {
            vk: 65,
            shift: true,
            ..KeyStroke::default()
        };
        let m = Macro {
            actions: vec![
                Action::new(ActionKind::Key {
                    key,
                    mode: PressMode::Down,
                }),
                Action::new(ActionKind::Click {
                    button: MouseButton::Right,
                    mode: PressMode::Down,
                    pos: None,
                }),
                Action::new(ActionKind::Wait {
                    ms: 60_000,
                    jitter_ms: 0,
                }),
            ],
            ..Macro::default()
        };
        engine.start_with(Job::Macro(m), device.clone());
        while engine.status().action != Some(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        engine.stop();
        let log = device.log();
        assert_eq!(log[3..], ["Right false", "key 65 false", "key 160 false"]);
    }

    fn until(what: impl Fn() -> bool) {
        let start = Instant::now();
        while !what() {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn holding_macro() -> Macro {
        Macro {
            id: 1,
            actions: vec![
                Action::new(ActionKind::Key {
                    key: KeyStroke {
                        vk: 65,
                        ..KeyStroke::default()
                    },
                    mode: PressMode::Down,
                }),
                Action::new(ActionKind::Wait {
                    ms: 200,
                    jitter_ms: 0,
                }),
                Action::new(ActionKind::Text {
                    text: "done".into(),
                }),
            ],
            ..Macro::default()
        }
    }

    #[test]
    fn pause_releases_and_resume_presses_again() {
        let device = Recording::default();
        let mut engine = Engine::new(|| {});
        engine.start_with(Job::Macro(holding_macro()), device.clone());
        until(|| engine.status().action == Some(1));
        engine.set_paused(true);
        until(|| engine.status().paused_at.is_some());
        let before = engine.status().action_started.unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(device.log(), ["key 65 true", "key 65 false"]);
        engine.set_paused(false);
        wait_until_done(&engine);
        assert_eq!(
            device.log(),
            [
                "key 65 true",
                "key 65 false",
                "key 65 true",
                "text done",
                "key 65 false"
            ]
        );
        assert!(before.elapsed() >= Duration::from_millis(300));
    }

    #[test]
    fn stop_works_while_paused() {
        let mut engine = Engine::new(|| {});
        engine.start_with(Job::Macro(holding_macro()), Recording::default());
        engine.set_paused(true);
        until(|| engine.status().paused_at.is_some());
        let start = Instant::now();
        engine.stop();
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_pause_extends_the_time_limit() {
        let device = Recording::default();
        let mut engine = Engine::new(|| {});
        let config = ClickerConfig {
            interval_ms: 100,
            limit: Limit::Seconds(1),
            ..ClickerConfig::default()
        };
        let start = Instant::now();
        engine.start_with(Job::Clicker(config), device.clone());
        until(|| engine.status().clicks >= 1);
        engine.set_paused(true);
        until(|| engine.status().paused_at.is_some());
        let count = device.log().len();
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(device.log().len(), count);
        engine.set_paused(false);
        wait_until_done(&engine);
        assert!(start.elapsed() >= Duration::from_millis(1550));
        assert!((9..=11).contains(&engine.status().clicks));
    }

    #[test]
    fn jitter_stays_in_range() {
        let mut rng = Rng::new();
        for _ in 0..1000 {
            assert!((90..=110).contains(&rng.jitter(100, 10)));
            assert!(rng.jitter(5, 50) <= 55);
        }
    }
}
