#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fixer;
mod icons;
mod settings;
mod tray_icon;
mod updates;
mod view;

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{
    App, AppHandle, AppSpec, ClipboardContent, Key, KeyEvent, LiveRegion, Tray, TrayEvent,
    TrayIcon, TraySpec, Tx, WindowOptions,
};

use fixer::Event;
use settings::Settings;

const APP_ID: &str = "dev.rlow.fixmyembed";
const APP_NAME: &str = "fix my embed";
const PULSE_SECS: f64 = 0.74;
const PANEL_EXIT_SECS: f64 = 0.20;
const EDGE_GAP: f32 = 10.0;
const FALLBACK_GAP: f32 = 4.0;
// A tray click can blur the panel before its click handler runs.
const TRAY_FOCUS_GRACE: f64 = 0.35;
// One clipboard write can trigger several notifications.
const OWN_ECHO_SECS: f64 = 3.0;
const DUPLICATE_READ_SECS: f64 = 1.0;

struct State {
    settings: Settings,
    update: updates::Status,
    last_event: Option<Event>,
    event_rev: u64,
    hover_svc: Option<usize>,
    switch_hover: bool,
    panel_open: bool,
    hide_at: Option<f64>,
    pulse_start: Option<f64>,
    pulse_frame: Option<usize>,
    own_write: Option<(u64, f64)>,
    last_clip: Option<(u64, f64)>,
    focus_closed_at: Option<f64>,
    reduced_motion: Cell<bool>,
    app: Option<AppHandle<State>>,
    tray: Arc<Mutex<Option<Tray>>>,
    config_path: Option<PathBuf>,
    focused_since_open: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            update: updates::Status::Idle,
            last_event: None,
            event_rev: 0,
            hover_svc: None,
            switch_hover: false,
            panel_open: true,
            hide_at: None,
            pulse_start: None,
            pulse_frame: None,
            own_write: None,
            last_clip: None,
            focus_closed_at: None,
            reduced_motion: Cell::new(false),
            app: None,
            tray: Arc::new(Mutex::new(None)),
            config_path: None,
            focused_since_open: false,
        }
    }
}

impl State {
    fn set_tray_icon(&self, icon: TrayIcon) {
        let guard = self.tray.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tray) = guard.as_ref() {
            let _ = tray.set_icon(icon);
        }
    }

    fn after_settings_change(&mut self) {
        if let Some(path) = &self.config_path {
            self.settings.save(path);
        }
        self.last_clip = None;
        if !self.settings.auto {
            self.pulse_start = None;
            self.pulse_frame = None;
        }
        self.refresh_tray();
    }

    fn start_pulse(&mut self, now: f64) {
        if self.reduced_motion.get() {
            self.pulse_start = None;
            self.pulse_frame = None;
            if self.settings.auto {
                self.set_tray_icon(tray_icon::base());
            }
            return;
        }
        self.pulse_start = Some(now);
        self.pulse_frame = Some(0);
        self.set_tray_icon(tray_icon::pulse_frame(0));
    }

    fn close_panel(&mut self, tx: &mut Tx) {
        if !self.panel_open {
            return;
        }
        self.panel_open = false;
        self.hover_svc = None;
        self.switch_hover = false;
        self.focused_since_open = false;
        self.hide_at = Some(tx.clock() + PANEL_EXIT_SECS);
        tx.animated();
        tx.wake_after(Duration::from_secs_f64(PANEL_EXIT_SECS + 0.03));
    }

    fn refresh_tray(&self) {
        if self.pulse_start.is_none() {
            self.set_tray_icon(if self.settings.auto {
                tray_icon::base()
            } else {
                tray_icon::paused()
            });
        }
    }
}

pub(crate) fn toggle_auto(s: &mut State, tx: &mut Tx) {
    s.settings.auto = !s.settings.auto;
    s.after_settings_change();
    tx.announce(
        format!(
            "Auto-replace {}",
            if s.settings.auto { "on" } else { "off" }
        ),
        LiveRegion::Polite,
    );
}

pub(crate) fn toggle_service(s: &mut State, idx: usize, tx: &mut Tx) {
    if let Some(flag) = s.settings.services.get_mut(idx) {
        *flag = !*flag;
        let on = *flag;
        s.after_settings_change();
        tx.announce(
            format!(
                "{} {}",
                fixer::SERVICES[idx].name,
                if on { "allowed" } else { "off" }
            ),
            LiveRegion::Polite,
        );
    }
}

fn open_panel(s: &mut State, token: Option<String>, tx: &mut Tx) -> bool {
    let Some(app) = &s.app else {
        return false;
    };
    if !s.panel_open {
        app.set_position(panel_position(tray_rect(&s.tray)));
        s.panel_open = true;
        s.hide_at = None;
        s.focused_since_open = false;
        s.focus_closed_at = None;
        tx.animated();
    }
    match token.filter(|t| !t.is_empty()) {
        Some(token) => app.activate(token),
        None => app.open(),
    }
    true
}

fn on_focus(s: &mut State, focused: bool, tx: &mut Tx) {
    if focused {
        if s.panel_open {
            s.focused_since_open = true;
        }
    } else if s.panel_open && s.focused_since_open {
        s.focus_closed_at = Some(tx.clock());
        s.close_panel(tx);
    }
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape && s.panel_open {
        s.close_panel(tx);
        return true;
    }
    false
}

fn on_close(s: &mut State, _tx: &mut Tx) {
    s.panel_open = false;
    s.hide_at = None;
    s.focused_since_open = false;
    s.hover_svc = None;
    s.switch_hover = false;
}

fn on_reopen(s: &mut State, _has_visible: bool, tx: &mut Tx) -> bool {
    open_panel(s, None, tx)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrayAction {
    Open,
    Close,
    Ignore,
}

fn tray_action(s: &State, now: f64) -> TrayAction {
    if s.panel_open {
        TrayAction::Close
    } else if s
        .focus_closed_at
        .is_some_and(|at| now - at <= TRAY_FOCUS_GRACE)
    {
        TrayAction::Ignore
    } else {
        TrayAction::Open
    }
}

fn on_tray_activate(s: &mut State, token: Option<String>, now: f64, tx: &mut Tx) {
    match tray_action(s, now) {
        TrayAction::Ignore => {}
        TrayAction::Close => s.close_panel(tx),
        TrayAction::Open => {
            open_panel(s, token, tx);
        }
    }
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if let Some(at) = s.hide_at
        && !s.panel_open
        && now >= at
    {
        s.hide_at = None;
        if let Some(app) = &s.app {
            app.close();
        }
        changed = true;
    }

    if let Some(start) = s.pulse_start {
        let k = ((now - start) / PULSE_SECS) as f32;
        if k >= 1.0 {
            s.pulse_start = None;
            s.pulse_frame = None;
            s.refresh_tray();
            changed = true;
        } else {
            let frame = tray_icon::pulse_frame_index(k);
            if s.pulse_frame != Some(frame) {
                s.pulse_frame = Some(frame);
                s.set_tray_icon(tray_icon::pulse_frame(frame));
            }
            tx.wake_after(Duration::ZERO);
        }
    }

    changed
}

// Keep hashes instead of clipboard contents.
fn hash_text(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn process_copy(s: &mut State, raw: &str, now: f64, tx: &mut Tx) {
    if raw.is_empty() {
        s.own_write = None;
        s.last_clip = None;
        return;
    }
    let hash = hash_text(raw);
    if let Some((own, at)) = s.own_write
        && hash == own
        && now - at < OWN_ECHO_SECS
    {
        s.last_clip = Some((hash, now));
        return;
    }
    if let Some((last, at)) = s.last_clip
        && last == hash
        && now - at < DUPLICATE_READ_SECS
    {
        return;
    }
    s.last_clip = Some((hash, now));
    s.own_write = None;

    let res = fixer::handle_copy(raw, &s.settings);
    s.event_rev = s.event_rev.wrapping_add(1);
    tx.announce(&res.event.tip, LiveRegion::Polite);
    s.last_event = Some(res.event);
    if let Some(fixed) = res.replacement {
        s.own_write = Some((hash_text(&fixed), now));
        tx.copy(fixed);
        s.start_pulse(now);
        tx.request_poll();
    }
    tx.animated();
}

fn on_clipboard_change(_s: &mut State, tx: &mut Tx) {
    tx.read_clipboard(|s: &mut State, content: &ClipboardContent, tx: &mut Tx| {
        let raw = content.text();
        let now = tx.clock();
        process_copy(s, raw, now, tx);
    });
}

fn tray_rect(slot: &Arc<Mutex<Option<Tray>>>) -> Option<[i32; 4]> {
    let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().and_then(Tray::rect)
}

// Coordinates include the shadow padding and use physical pixels.
fn place_window(
    tray_rect: Option<[i32; 4]>,
    work_area: ((i32, i32), (u32, u32)),
    scale: f32,
) -> (i32, i32) {
    let s = if scale.is_finite() && scale > 0.1 {
        scale
    } else {
        1.0
    };
    let ((wx, wy), (ww, wh)) = work_area;
    let (wx, wy, ww, wh) = (wx as f32, wy as f32, ww as f32, wh as f32);
    let win_w = view::WIN_W * s;
    let win_h = view::WIN_H * s;
    let (x, y) = if let Some([left, top, w, _h]) = tray_rect {
        let pad_x = view::PAD_X * s;
        let panel_w = view::PANEL_W * s;
        let min_left = wx + pad_x;
        let max_left = (wx + ww - pad_x - panel_w).max(min_left);
        let centered = left as f32 + w as f32 * 0.5 - panel_w * 0.5;
        let panel_left = centered.clamp(min_left, max_left);
        let panel_bottom = top as f32 - EDGE_GAP * s;
        (
            panel_left - pad_x,
            panel_bottom + view::PAD_BOTTOM * s - win_h,
        )
    } else {
        let gap = FALLBACK_GAP * s;
        (wx + ww - win_w - gap, wy + wh - win_h - gap)
    };
    let max_x = (wx + ww - win_w).max(wx);
    let max_y = (wy + wh - win_h).max(wy);
    (
        x.clamp(wx, max_x).round() as i32,
        y.clamp(wy, max_y).round() as i32,
    )
}

fn panel_position(rect: Option<[i32; 4]>) -> (i32, i32) {
    let displays = rune::displays();
    let chosen = rect
        .and_then(|[left, top, w, h]| {
            let cx = left + w / 2;
            let cy = top + h / 2;
            displays.iter().find(|d| {
                let (dx, dy) = d.position;
                cx >= dx && cx < dx + d.size.0 as i32 && cy >= dy && cy < dy + d.size.1 as i32
            })
        })
        .or_else(|| displays.iter().find(|d| d.primary))
        .or_else(|| displays.first());
    match chosen {
        Some(d) => place_window(rect, d.work_area(), d.scale as f32),
        None => place_window(rect, ((0, 0), (1920, 1080)), 1.0),
    }
}

fn install_tray(app: AppHandle<State>, slot: &Arc<Mutex<Option<Tray>>>, auto: bool) -> bool {
    let spec = TraySpec::new(
        APP_ID,
        APP_NAME,
        if auto {
            tray_icon::base()
        } else {
            tray_icon::paused()
        },
    )
    .tooltip(APP_NAME);
    let app_for_cb = app;
    match Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token } => {
            app_for_cb.update(move |s, tx| {
                let now = tx.clock();
                on_tray_activate(s, token, now, tx);
            });
        }
        TrayEvent::HostChanged(true) => {
            app_for_cb.update(|s, _| s.refresh_tray());
        }
        _ => {}
    }) {
        Ok(tray) => {
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(tray);
            true
        }
        Err(err) => {
            eprintln!("fix my embed: tray unavailable: {err}");
            false
        }
    }
}

fn window_options(start_visible: bool) -> WindowOptions {
    WindowOptions::default()
        .transparent(true)
        .borderless(true)
        .always_on_top(true)
        .visible(start_visible)
        .resizable(false)
        .min_size((0.0, 0.0))
        .max_size((view::WIN_W, view::WIN_H))
        .windows(|w| {
            w.tool_window(true)
                .skip_taskbar(true)
                .undecorated_shadow(false)
        })
}

#[cfg(feature = "tooling")]
mod scenes;

#[cfg(windows)]
mod setup;

fn main() {
    #[cfg(windows)]
    if setup::handle_launch() {
        return;
    }

    let headless = rune::is_headless();
    let updated = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--updated");
    if !headless && !rune::single_instance(APP_ID) {
        return;
    }

    let config_path = if headless {
        None
    } else {
        Settings::config_path()
    };
    let settings = if headless {
        Settings::default()
    } else {
        config_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default()
    };

    let tray_slot: Arc<Mutex<Option<Tray>>> = Arc::new(Mutex::new(None));

    let spec = AppSpec::<State> {
        #[cfg(feature = "tooling")]
        scenes: scenes::SCENES,
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new(
            APP_NAME,
            (view::WIN_W, view::WIN_H),
            State::default,
            view::view,
        )
    };
    let app = App::new(spec);
    let handle = app.handle();
    let tray_ok = if headless {
        false
    } else {
        install_tray(handle.clone(), &tray_slot, settings.auto)
    };
    if !headless {
        updates::schedule(handle.clone());
    }
    let start_visible = updated
        || headless
        || !tray_ok
        || std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--show");
    if start_visible
        && !headless
        && let Some(rect) = tray_rect(&tray_slot)
    {
        handle.set_position(panel_position(Some(rect)));
    }

    let state_tray = Arc::clone(&tray_slot);
    let mut app = app
        .window_options(window_options(start_visible))
        .keep_running()
        .task_pool_keep_threads(0)
        .clipboard_keep_alive(Some(Duration::from_secs(30)))
        .frame_latency(1)
        .on_clipboard_change(on_clipboard_change)
        .on_focus(on_focus)
        .on_close(on_close)
        .on_reopen(on_reopen)
        .color_scheme(rune::ColorScheme::Dark)
        .init(move || State {
            settings,
            panel_open: start_visible,
            app: Some(handle),
            tray: state_tray,
            config_path,
            ..State::default()
        });
    if !cfg!(target_os = "windows") {
        app = app.pipeline_cache(false);
    }
    if tray_ok && !headless {
        app = app.release_gpu_when_closed();
        if !start_visible {
            app = app.windowless();
        }
    }
    app.run();
    drop(tray_slot.lock().unwrap_or_else(|e| e.into_inner()).take());
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, KeyEvent, Mods, Runtime};

    pub(super) fn runtime(state: State) -> Runtime<State> {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view::view, (view::WIN_W, view::WIN_H), env);
        rt.frame(0.0);
        rt
    }

    #[test]
    fn tapping_the_switch_springs_the_knob_across() {
        let mut state = State::default();
        state.settings.auto = false;
        let mut rt = runtime(state);
        let knob_x = |rt: &Runtime<State>| rt.presented("knob").unwrap().0[0];
        let off = knob_x(&rt);

        let (x, y) = rt.find("switch").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            rt.state.settings.auto,
            "clicking the switch turns auto-replace on"
        );
        let mid = knob_x(&rt);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let on = knob_x(&rt);
        assert!(
            off < mid && mid < on,
            "knob travels: {off} -> {mid} -> {on}"
        );
        assert!(
            (on - off - 18.0).abs() < 0.01,
            "knob rests 18 points to the right: {off} -> {on}"
        );
    }

    #[test]
    fn hovering_a_tile_shows_its_hint_and_clicking_toggles_the_service() {
        let mut rt = runtime(State::default());
        let (x, y) = rt.find("svc-instagram").unwrap();
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.hover_svc,
            Some(1),
            "hovering Instagram shows its hint"
        );

        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(
            !rt.state.settings.services[1],
            "clicking the tile disables Instagram"
        );
        assert_eq!(
            rt.state.hover_svc,
            Some(1),
            "hint stays while the pointer is still over the tile"
        );

        rt.pointer_move(2.0, 2.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.hover_svc, None,
            "leaving the tile restores the last event"
        );
    }

    #[test]
    fn toggling_auto_from_the_label_updates_the_idle_line() {
        let mut rt = runtime(State::default());
        assert_eq!(rt.state.last_event, None);
        let (x, y) = rt.find("auto-label").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings.auto);
    }

    #[test]
    fn escape_closes_the_panel_and_poll_clears_the_pending_hide() {
        let mut rt = runtime(State::default());
        assert!(rt.find("panel").is_some());
        rt.update(|s, tx| {
            let ev = KeyEvent {
                key: Key::Escape,
                mods: Mods::default(),
            };
            assert!(on_key(s, &ev, tx), "Escape is consumed");
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.panel_open);
        let hide_at = rt.state.hide_at.expect("hide is scheduled");
        rt.update(|s, tx| {
            poll(s, hide_at - 0.05, tx);
        });
        assert!(
            rt.state.hide_at.is_some(),
            "still waiting for the exit transition"
        );
        rt.update(|s, tx| {
            assert!(poll(s, hide_at + 0.05, tx), "poll reports the hide");
        });
        assert!(
            rt.state.hide_at.is_none(),
            "poll hides the native window after the exit transition"
        );
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            rt.find("panel").is_none(),
            "panel is gone after the exit transition"
        );
    }

    #[test]
    fn panel_matches_the_approved_dimensions() {
        let rt = runtime(State::default());
        let panel = rt.presented("panel").expect("panel shown").0;
        assert!(
            (panel[0] - view::PAD_X).abs() < 0.01,
            "panel x {}",
            panel[0]
        );
        assert!(
            (panel[1] - view::PAD_TOP).abs() < 0.01,
            "panel y {}",
            panel[1]
        );
        assert!(
            (panel[2] - view::PANEL_W).abs() < 0.01,
            "panel width {}",
            panel[2]
        );
        let bar = rt.presented("event-bar").expect("event bar shown").0;
        assert!(
            (bar[2] - view::PANEL_W).abs() < 0.01,
            "event bar spans the panel: {}",
            bar[2]
        );
        assert!(
            (bar[3] - 44.0).abs() < 0.6,
            "event bar is 44 points tall: {}",
            bar[3]
        );
        let tile = rt.presented("svc-x").expect("tile shown").0;
        assert!((tile[2] - 38.5).abs() < 0.05, "tile width {}", tile[2]);
        assert!((tile[3] - 39.0).abs() < 0.01, "tile height {}", tile[3]);
    }

    #[test]
    fn pulse_steps_frames_and_stops_at_rest() {
        let state = State {
            pulse_start: Some(0.0),
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(|s, tx| {
            assert!(!poll(s, 0.25, tx), "mid-pulse frame schedules the next one");
        });
        assert!(rt.state.pulse_start.is_some());
        let first = rt.state.pulse_frame.expect("a pulse frame was picked");
        rt.update(|s, tx| {
            assert!(poll(s, 0.74, tx), "the last poll ends the pulse");
        });
        assert!(rt.state.pulse_start.is_none(), "pulse ends after 0.74 s");
        assert!(rt.state.pulse_frame.is_none());
        assert!(first < tray_icon::PULSE_FRAMES);
    }

    #[test]
    fn reduced_motion_skips_the_tray_pulse() {
        let mut rt = runtime(State::default());
        rt.set_system_reduced_motion(true);
        rt.frame(1.0 / 60.0);
        assert!(
            rt.state.reduced_motion.get(),
            "the view mirrors the OS preference"
        );
        rt.update(|s, _tx| s.start_pulse(1.0));
        assert!(
            rt.state.pulse_start.is_none(),
            "no pulse frames under reduced motion"
        );
        assert!(rt.state.pulse_frame.is_none());
    }

    #[test]
    fn focused_tile_activates_on_enter() {
        let mut rt = runtime(State::default());
        let (x, y) = rt.find("svc-instagram").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings.services[1]);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(
            rt.state.settings.services[1],
            "Enter activates the focused service tile"
        );
    }

    #[test]
    fn focused_switch_activates_on_enter() {
        let mut state = State::default();
        state.settings.auto = false;
        let mut rt = runtime(state);
        let (x, y) = rt.find("switch").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.settings.auto);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings.auto, "Enter toggles the focused switch");
    }

    #[test]
    fn disabled_tile_click_re_enables_service() {
        let mut state = State::default();
        state.settings.services[1] = false;
        let mut rt = runtime(state);
        let (x, y) = rt.find("svc-instagram").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(
            rt.state.settings.services[1],
            "the strike overlay does not block clicks"
        );
    }

    #[test]
    fn clipboard_fix_and_toggles_emit_polite_announcements() {
        let mut rt = runtime(State::default());
        rt.update(|s, tx| {
            process_copy(s, "https://x.com/jack/status/20?s=20", 1.0, tx);
            let notes: Vec<(String, LiveRegion)> = tx
                .requested()
                .announcements()
                .map(|(t, how)| (t.to_owned(), how))
                .collect();
            assert!(
                notes
                    .iter()
                    .any(|(t, how)| t == "fixed x.com → fixupx.com" && *how == LiveRegion::Polite),
                "fix is announced politely: {notes:?}"
            );
        });
        assert_eq!(rt.state.event_rev, 1);
        assert!(rt.state.last_event.is_some());
        rt.update(|s, tx| {
            toggle_service(s, 1, tx);
            assert!(
                tx.requested()
                    .announcements()
                    .any(|(t, _)| t == "Instagram off")
            );
        });
        rt.update(|s, tx| {
            toggle_auto(s, tx);
            assert!(
                tx.requested()
                    .announcements()
                    .any(|(t, _)| t == "Auto-replace off")
            );
        });
    }

    #[test]
    fn own_write_echo_is_skipped_and_cleared_once_the_clipboard_moves_on() {
        let state = State {
            own_write: Some((hash_text("https://fixupx.com/a"), 10.0)),
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(|s, tx| process_copy(s, "https://fixupx.com/a", 10.05, tx));
        assert_eq!(rt.state.event_rev, 0, "echo produces no event");
        assert!(
            rt.state.own_write.is_some(),
            "the token stays for further echo notifications"
        );
        rt.update(|s, tx| process_copy(s, "https://x.com/a", 10.2, tx));
        assert_eq!(rt.state.event_rev, 1);
        assert_eq!(
            rt.state.own_write,
            Some((hash_text("https://fixupx.com/a"), 10.2))
        );
        rt.update(|s, tx| process_copy(s, "hello", 11.0, tx));
        assert!(rt.state.own_write.is_none());
        assert_eq!(rt.state.event_rev, 2);
        rt.update(|s, tx| process_copy(s, "https://fixupx.com/a", 20.0, tx));
        assert_eq!(rt.state.event_rev, 3);
        assert_eq!(rt.state.last_event.as_ref().unwrap().meta, "no change");
    }

    #[test]
    fn enabling_auto_allows_an_immediate_retry() {
        let mut rt = runtime(State::default());
        rt.update(toggle_auto);
        rt.update(|s, tx| process_copy(s, "https://x.com/a", 10.0, tx));
        assert!(rt.state.own_write.is_none());
        rt.update(toggle_auto);
        rt.update(|s, tx| process_copy(s, "https://x.com/a", 10.1, tx));
        assert_eq!(
            rt.state.own_write,
            Some((hash_text("https://fixupx.com/a"), 10.1))
        );
    }

    #[test]
    fn duplicate_read_of_same_text_counts_once() {
        let mut rt = runtime(State::default());
        rt.update(|s, tx| process_copy(s, "https://x.com/a", 10.0, tx));
        let rev = rt.state.event_rev;
        assert_eq!(rev, 1);
        rt.update(|s, tx| process_copy(s, "https://x.com/a", 10.01, tx));
        assert_eq!(
            rt.state.event_rev, rev,
            "a second read of the same text is dropped"
        );
        rt.update(|s, tx| process_copy(s, "https://x.com/a", 12.0, tx));
        assert_eq!(rt.state.event_rev, rev + 1);
    }

    #[test]
    fn empty_clipboard_clears_state_without_an_event() {
        let state = State {
            own_write: Some((hash_text("https://fixupx.com/a"), 10.0)),
            last_clip: Some((123, 10.0)),
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(|s, tx| process_copy(s, "", 10.5, tx));
        assert!(rt.state.own_write.is_none());
        assert!(rt.state.last_clip.is_none());
        assert_eq!(rt.state.event_rev, 0);
    }

    #[test]
    fn tray_click_after_focus_loss_does_not_reopen() {
        let state = State {
            panel_open: true,
            focused_since_open: true,
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(|s, _| {
            let mut tx = Tx::default();
            on_focus(s, false, &mut tx);
        });
        assert!(!rt.state.panel_open);
        assert_eq!(rt.state.focus_closed_at, Some(0.0));
        assert_eq!(
            tray_action(&rt.state, 0.1),
            TrayAction::Ignore,
            "the tray click that took focus only closes"
        );
        assert_eq!(
            tray_action(&rt.state, 1.0),
            TrayAction::Open,
            "a later tray click opens the panel"
        );
        let state = State {
            panel_open: true,
            ..Default::default()
        };
        assert_eq!(
            tray_action(&state, 1.0),
            TrayAction::Close,
            "a tray click closes an open panel"
        );
    }

    #[test]
    fn auto_off_cancels_pulse_and_resets_state() {
        let state = State {
            pulse_start: Some(1.0),
            pulse_frame: Some(3),
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(toggle_auto);
        assert!(!rt.state.settings.auto);
        assert!(rt.state.pulse_start.is_none());
        assert!(rt.state.pulse_frame.is_none());
    }

    #[test]
    fn alt_f4_close_clears_hover_state() {
        let state = State {
            hover_svc: Some(2),
            switch_hover: true,
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(|s, _| {
            let mut tx = Tx::default();
            on_close(s, &mut tx);
        });
        assert!(rt.state.hover_svc.is_none());
        assert!(!rt.state.switch_hover);
        assert!(!rt.state.panel_open);
    }

    #[test]
    fn escape_when_closed_is_not_consumed() {
        let state = State {
            panel_open: false,
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(|s, tx| {
            let ev = KeyEvent {
                key: Key::Escape,
                mods: Mods::default(),
            };
            assert!(!on_key(s, &ev, tx));
        });
    }

    #[test]
    fn tray_hides_after_focus_loss_only_once_it_was_focused() {
        let state = State {
            panel_open: true,
            focused_since_open: false,
            ..Default::default()
        };
        let mut rt = runtime(state);
        rt.update(|s, _| {
            let mut tx = Tx::default();
            on_focus(s, false, &mut tx);
        });
        assert!(
            rt.state.panel_open,
            "focus loss before the panel was focused is ignored"
        );
        rt.update(|s, _| {
            let mut tx = Tx::default();
            on_focus(s, true, &mut tx);
            on_focus(s, false, &mut tx);
        });
        assert!(!rt.state.panel_open, "clicking outside closes the panel");
    }

    fn panel_rect_in(pos: (i32, i32), s: f32) -> (f32, f32, f32, f32) {
        (
            pos.0 as f32 + view::PAD_X * s,
            pos.1 as f32 + view::PAD_TOP * s,
            view::PANEL_W * s,
            view::PANEL_H * s,
        )
    }

    #[test]
    fn window_sits_above_the_tray_and_clamps_inside_the_work_area() {
        let work = ((0, 0), (1920, 1040));
        let pos = place_window(Some([1800, 1040, 24, 24]), work, 1.0);
        assert_eq!(pos, (1480, 807));
        assert!(
            pos.0 + view::WIN_W as i32 <= 1920,
            "window fits horizontally: {pos:?}"
        );
        assert!(
            pos.1 + view::WIN_H as i32 <= 1040,
            "window fits vertically: {pos:?}"
        );
        let (pl, pt, pw, ph) = panel_rect_in(pos, 1.0);
        assert!(pl + pw <= 1920.0 && (pl + pw - (1920.0 - view::PAD_X)).abs() < 1.0);
        assert!(
            (pt + ph - (1040.0 - view::PAD_BOTTOM)).abs() < 1.0,
            "panel bottom {}",
            pt + ph
        );

        let mid = place_window(Some([300, 1000, 24, 24]), work, 1.0);
        assert_eq!(mid, (92, 785));
        let (pl, pt, _pw, ph) = panel_rect_in(mid, 1.0);
        assert!(
            (pl - 118.0).abs() < 1.0,
            "panel centred under the icon at x=312"
        );
        assert!(
            (pt + ph - (1000.0 - EDGE_GAP)).abs() < 1.0,
            "panel sits 10 px above the tray"
        );
        let low = place_window(Some([300, 1032, 24, 24]), work, 1.0);
        assert_eq!(low, (92, 807));
        let (_, lt, _, lh) = panel_rect_in(low, 1.0);
        assert!(
            (lt + lh - (1040.0 - view::PAD_BOTTOM)).abs() < 1.0,
            "shadow padding stays on screen"
        );
        let left = place_window(Some([10, 1032, 24, 24]), work, 1.0);
        assert_eq!(left.0, 0);
        assert_eq!(panel_rect_in(left, 1.0).0, view::PAD_X);

        let fallback = place_window(None, work, 1.0);
        assert_eq!(fallback, (1476, 803));
        assert_eq!(fallback.0 + view::WIN_W as i32, 1916);
        assert!((fallback.1 as f32 + view::WIN_H - 1036.0).abs() < 1.0);

        let scaled_work = ((0, 0), (2880, 1560));
        let scaled = place_window(Some([2700, 1560, 36, 36]), scaled_work, 1.5);
        assert_eq!(scaled, (2220, 1211));
        assert!(scaled.0 as f32 + view::WIN_W * 1.5 <= 2880.0 + 0.01);
        assert!(scaled.1 as f32 + view::WIN_H * 1.5 <= 1560.0 + 0.01);
        let (_, st, _, ph) = panel_rect_in(scaled, 1.5);
        assert!((st + ph - (1560.0 - view::PAD_BOTTOM * 1.5)).abs() < 1.5);

        let tiny = place_window(Some([50, 200, 20, 20]), ((0, 0), (200, 120)), 1.0);
        assert_eq!(tiny, (0, 0));
        assert_eq!(place_window(None, work, 0.0), fallback);
    }
}
