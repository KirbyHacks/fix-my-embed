use super::{State, fixer};

fn reset_scene(s: &mut State) {
    *s = State {
        app: s.app.take(),
        tray: s.tray.clone(),
        ..State::default()
    };
}

fn scene_copy(s: &mut State, raw: &str) {
    reset_scene(s);
    let res = fixer::handle_copy(raw, &s.settings);
    s.last_event = Some(res.event);
    s.event_rev = 1;
}

fn scene_idle(s: &mut State) {
    reset_scene(s);
}

fn scene_fix(s: &mut State) {
    scene_copy(s, "https://x.com/jack/status/20?s=20");
}

fn scene_instagram(s: &mut State) {
    scene_copy(s, "https://www.instagram.com/p/DIUyA1DTBf9/?igsh=abc123");
}

fn scene_already(s: &mut State) {
    scene_copy(s, "https://fixupx.com/jack/status/20");
}

fn scene_hint(s: &mut State) {
    reset_scene(s);
    s.hover_svc = Some(2);
}

fn scene_service_off_hint(s: &mut State) {
    reset_scene(s);
    s.settings.services[2] = false;
    s.hover_svc = Some(2);
}

fn scene_service_off(s: &mut State) {
    reset_scene(s);
    s.settings.services[2] = false;
    let res = fixer::handle_copy(
        "https://www.tiktok.com/@etymologynerd/video/7337334729865284907?_t=8xYz&_r=1",
        &s.settings,
    );
    s.last_event = Some(res.event);
    s.event_rev = 1;
}

fn scene_paused(s: &mut State) {
    reset_scene(s);
    s.settings.auto = false;
    let res = fixer::handle_copy("https://x.com/jack/status/20?s=20", &s.settings);
    s.last_event = Some(res.event);
    s.event_rev = 1;
}

fn scene_text(s: &mut State) {
    scene_copy(
        s,
        "New drop: https://x.com/jack/status/20?s=20 and https://www.instagram.com/p/DIUyA1DTBf9/?igsh=abc123",
    );
}

fn scene_unsupported(s: &mut State) {
    scene_copy(s, "https://example.com/article/embed-guide?id=42");
}

type Scene = (&'static str, fn(&mut State));

pub(super) const SCENES: &[Scene] = &[
    ("idle", scene_idle),
    ("fix", scene_fix),
    ("instagram", scene_instagram),
    ("already", scene_already),
    ("hint", scene_hint),
    ("off-hint", scene_service_off_hint),
    ("service-off", scene_service_off),
    ("paused", scene_paused),
    ("text", scene_text),
    ("unsupported", scene_unsupported),
];
