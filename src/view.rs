use std::borrow::Cow;

use rune::tok::motion;
use rune::{
    Color, Cursor, Curve, Cx, Easing, El, Family, Shadow, Span, Spring, SpringPair, TextStyle,
    Transition, col, el, icon, rich, row, text,
};

use crate::State;
use crate::fixer::{self, Event, Glyph, Role, SERVICES, Service, Tone};
use crate::icons;

pub const PANEL_W: f32 = 388.0;
pub const PANEL_H: f32 = 178.6;
pub const PAD_X: f32 = 26.0;
pub const PAD_TOP: f32 = 26.0;
pub const PAD_BOTTOM: f32 = 28.0;
pub const WIN_W: f32 = PANEL_W + PAD_X * 2.0;
pub const WIN_H: f32 = PAD_TOP + PANEL_H + PAD_BOTTOM;

const PANEL_PAD_X: f32 = 19.0;
const PANEL_PAD_TOP: f32 = 19.0;
const TILE_H: f32 = 39.0;
const TILE_GAP: f32 = 6.0;

#[inline]
fn c(rgb: u32) -> Color {
    Color::srgb(rgb)
}

#[inline]
fn ca(rgb: u32, a: f32) -> Color {
    Color::srgb(rgb).alpha(a)
}

const PANEL_BG: u32 = 0x101010;
const PANEL_BORDER: u32 = 0x303030;
const EVENT_BG: u32 = 0x0b0b0b;
const EVENT_BORDER: u32 = 0x252525;

const WHITE: u32 = 0xffffff;
const PRIMARY: u32 = 0xf5f5f5;
const TEXT_AUTO: u32 = 0xaaaaaa;
const TEXT_META: u32 = 0x909090;

const TILE_ICON: u32 = 0xe6e6e6;
const TILE_TOP: u32 = 0x252525;
const TILE_BOTTOM: u32 = 0x1d1d1d;
const TILE_BORDER: u32 = 0x343434;
const TILE_HOVER: u32 = 0x262626;
const TILE_HOVER_BORDER: u32 = 0x4a4a4a;

const TILE_OFF_BG: u32 = 0x161616;
const TILE_OFF_BORDER: u32 = 0x202020;
const TILE_OFF_ICON: u32 = 0x4b4b4b;
const TILE_OFF_HOVER_BG: u32 = 0x1a1a1a;
const TILE_OFF_HOVER_BORDER: u32 = 0x343434;
const TILE_OFF_HOVER_ICON: u32 = 0x8a8a8a;
const STRIKE: u32 = 0x6f6f6f;
const STRIKE_HOVER: u32 = 0x8a8a8a;

const SWITCH_OFF: u32 = 0x333333;
const KNOB_OFF: u32 = 0xbbbbbb;
const KNOB_ON: u32 = 0x0b0b0b;

const HOST: u32 = 0xb9b9b9;
const ARROW: u32 = 0x8a8a8a;
const PLAIN: u32 = 0x858585;
const GLYPH_HINT: u32 = 0xc4c4c4;
const GLYPH_MUTED: u32 = 0x6a6a6a;
const MUTED_HOST: u32 = 0x9a9a9a;
const MUTED_PLAIN: u32 = 0x727272;
const MUTED_TO: u32 = 0x6f6f6f;

const BRAND_FONT: TextStyle = TextStyle::new(17.0, 650.0)
    .family(Family::Named("Segoe UI"))
    .lh(20.4)
    .tracking(-0.55);
const AUTO_FONT: TextStyle = TextStyle::new(12.0, 400.0)
    .family(Family::Named("Segoe UI"))
    .lh(16.2);
const EVENT_FONT: TextStyle = TextStyle::new(11.5, 400.0)
    .family(Family::SystemMono)
    .lh(16.6);
const META_FONT: TextStyle = TextStyle::new(10.5, 400.0)
    .family(Family::SystemMono)
    .lh(15.2)
    .tracking(0.105);

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.press_on_return();
    s.reduced_motion.set(cx.system_reduced_motion());
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(Color::TRANSPARENT)
        .items_center()
        .pt(PAD_TOP);
    if s.panel_open {
        root = root.child(panel(s));
    }
    root
}

fn panel(s: &State) -> El {
    // Clip the panel contents without clipping the shadow.
    let surface = col()
        .key("panel-surface")
        .w_full()
        .fill(c(PANEL_BG))
        .radius(18.0)
        .border(1.0, c(PANEL_BORDER))
        .clip_rounded(18.0)
        .child(top(s))
        .child(event_bar(s));

    col()
        .key("panel")
        .w(PANEL_W)
        .radius(18.0)
        .box_shadow(Shadow {
            x: 0.0,
            y: 8.0,
            blur: 18.0,
            spread: -2.0,
            color: ca(0x000000, 0.62),
            inset: false,
        })
        .box_shadow(Shadow {
            x: 0.0,
            y: 2.0,
            blur: 6.0,
            spread: 0.0,
            color: ca(0x000000, 0.46),
            inset: false,
        })
        .role("dialog")
        .label("fix my embed")
        .transition(
            Transition::offset(0.0, 6.0)
                .combined(Transition::scale(0.975))
                .springs(SpringPair::new(
                    Spring::new(0.24, 0.0),
                    Spring::new(0.16, 0.0),
                )),
        )
        .child(surface)
}

fn top(s: &State) -> El {
    let mut services = row()
        .key("services")
        .w_full()
        .gap(TILE_GAP)
        .mt(20.0)
        .mb(17.0)
        .role("group")
        .label("Allowed services");
    for (idx, svc) in SERVICES.iter().enumerate() {
        services = services.child(tile(s, idx, svc));
    }
    col()
        .w_full()
        .px(PANEL_PAD_X)
        .pt(PANEL_PAD_TOP)
        .child(header(s))
        .child(services)
}

fn header(s: &State) -> El {
    let on = s.settings.auto;
    let brand = text("fix my embed")
        .key("brand")
        .font(BRAND_FONT)
        .color(c(WHITE));
    use crate::updates::Status;
    let brand = match &s.update {
        Status::Idle => brand,
        state => {
            let label = match state {
                Status::Available(offer) => format!("Update {}", offer.version),
                Status::Failed(_) => "Retry update".into(),
                _ => "Updating...".into(),
            };
            let button = row()
                .key("update")
                .role("button")
                .label(label.clone())
                .focusable(!matches!(state, Status::Installing))
                .cursor(Cursor::Pointer)
                .items_center()
                .px(7.0)
                .h(19.0)
                .radius(5.0)
                .fill(c(WHITE))
                .on_press(crate::updates::install)
                .child(
                    text(label)
                        .font(META_FONT)
                        .color(c(0x101010))
                        .nowrap()
                        .truncate(),
                );
            row().items_center().gap(10.0).child(brand).child(button)
        }
    };
    let auto_label = text("Auto-replace from clipboard")
        .key("auto-label")
        .font(AUTO_FONT)
        .color(c(TEXT_AUTO))
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut State, tx: &mut rune::Tx| crate::toggle_auto(s, tx));
    let heading = col()
        .gap(3.0)
        .grow(1.0)
        .min_w(0.0)
        .child(brand)
        .child(auto_label);

    let halo = el()
        .key("switch-halo")
        .absolute(-4.0, -4.0)
        .size(50.0, 32.0)
        .radius(16.0)
        .fill(ca(WHITE, 0.07))
        .opacity(if s.switch_hover { 1.0 } else { 0.0 })
        .opacity_motion(Curve::tween(0.14, Easing::EASE_OUT));

    let knob = el()
        .key("knob")
        .size(18.0, 18.0)
        .radius(9.0)
        .fill(c(if on { KNOB_ON } else { KNOB_OFF }))
        .absolute(if on { 21.0 } else { 3.0 }, 3.0)
        .motion(motion::POP);

    let switch = el()
        .key("switch")
        .role("switch")
        .label("Auto-replace from clipboard")
        .checked(on)
        .focusable(true)
        .size(42.0, 24.0)
        .radius(12.0)
        .fill(c(if on { WHITE } else { SWITCH_OFF }))
        .motion(Spring::new(0.18, 0.0))
        .focus_ring(2.0, 2.0, c(PRIMARY))
        .cursor(Cursor::Pointer)
        .on_hover_change(|s: &mut State, inside, _| s.switch_hover = inside)
        .on_press(|s: &mut State, tx: &mut rune::Tx| crate::toggle_auto(s, tx))
        .child(knob);

    let switch_wrap = el()
        .key("switch-wrap")
        .size(42.0, 24.0)
        .child(halo)
        .child(switch);

    row()
        .key("header")
        .w_full()
        .items_center()
        .gap(12.0)
        .child(icon(&icons::MARK, 34.0).key("brand-mark").color(c(WHITE)))
        .child(heading)
        .child(switch_wrap)
}

fn tile(s: &State, idx: usize, svc: &Service) -> El {
    let on = s.settings.enabled(idx);
    let (icon_color, hover_icon) = if on {
        (TILE_ICON, WHITE)
    } else {
        (TILE_OFF_ICON, TILE_OFF_HOVER_ICON)
    };
    let mut tile = el()
        .key(format!("svc-{}", svc.id))
        .role("button")
        .label(format!("{} to {}", svc.name, svc.host))
        .checked(on)
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(TILE_H)
        .radius(10.0)
        .center()
        .cursor(Cursor::Pointer)
        .focus_ring(2.0, 1.0, c(PRIMARY))
        .hover_group()
        .hover_motion(
            Curve::tween(0.14, Easing::EASE_OUT),
            Curve::tween(0.14, Easing::EASE_OUT),
        )
        .press_scale(0.95)
        .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::POP)
        .on_hover_change(move |s: &mut State, inside, _| set_hover_svc(s, Some(idx), inside))
        .on_focus_change(move |s: &mut State, focused, _| set_hover_svc(s, Some(idx), focused))
        .on_press(move |s: &mut State, tx: &mut rune::Tx| crate::toggle_service(s, idx, tx))
        .child(
            icon(svc.icon, 18.0)
                .color(c(icon_color))
                .group_color(c(hover_icon)),
        );

    if on {
        tile = tile
            .fill(c(TILE_TOP))
            .gradient(c(TILE_TOP), c(TILE_BOTTOM))
            .border(1.0, c(TILE_BORDER))
            .hover_fill(c(TILE_HOVER))
            .hover_border(c(TILE_HOVER_BORDER));
    } else {
        let strike = el()
            .key("strike")
            .size(23.0, 1.6)
            .radius(1.0)
            .fill(c(STRIKE))
            .group_fill(c(STRIKE_HOVER))
            .rotate(-42.0_f32.to_radians());
        let overlay = el()
            .key("strike-overlay")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center()
            .child(strike);
        tile = tile
            .fill(c(TILE_OFF_BG))
            .border(1.0, c(TILE_OFF_BORDER))
            .hover_fill(c(TILE_OFF_HOVER_BG))
            .hover_border(c(TILE_OFF_HOVER_BORDER))
            .child(overlay);
    }
    tile
}

fn set_hover_svc(s: &mut State, idx: Option<usize>, active: bool) {
    if active {
        s.hover_svc = idx;
    } else if s.hover_svc == idx {
        s.hover_svc = None;
    }
}

fn shown_event(s: &State) -> (Cow<'_, Event>, String) {
    if let Some(idx) = s.hover_svc.filter(|&i| i < SERVICES.len()) {
        let enabled = s.settings.enabled(idx);
        return (
            Cow::Owned(fixer::ev_hint(idx, enabled)),
            format!("hint-{idx}-{}", enabled as u8),
        );
    }
    if let Some(ev) = &s.last_event {
        return (Cow::Borrowed(ev), format!("last-{}", s.event_rev));
    }
    (
        Cow::Owned(fixer::ev_idle(s.settings.auto)),
        format!("idle-{}", s.settings.auto as u8),
    )
}

fn role_color(tone: Tone, role: Role) -> Color {
    let rgb = match (tone, role) {
        (Tone::Fix, Role::To) | (Tone::Hint, Role::To) => WHITE,
        (Tone::Fix | Tone::Hint, Role::Plain) => PLAIN,
        (Tone::Fix | Tone::Hint, Role::Host) => HOST,
        (Tone::Fix | Tone::Hint, Role::Arrow) => ARROW,
        (Tone::Muted, Role::Plain) => MUTED_PLAIN,
        (Tone::Muted, Role::Host) => MUTED_HOST,
        (Tone::Muted, Role::Arrow) => ARROW,
        (Tone::Muted, Role::To) => MUTED_TO,
    };
    c(rgb)
}

fn glyph_color(tone: Tone) -> Color {
    c(match tone {
        Tone::Fix => WHITE,
        Tone::Hint => GLYPH_HINT,
        Tone::Muted => GLYPH_MUTED,
    })
}

fn event_bar(s: &State) -> El {
    let (event, key) = shown_event(s);
    let gc = glyph_color(event.tone);
    let glyph = match event.glyph {
        Glyph::Check => icon(&icons::CHECK, 13.0).key("event-glyph-icon").color(gc),
        Glyph::Svc(idx) => icon(SERVICES[idx].icon, 13.0)
            .key("event-glyph-icon")
            .color(gc),
        Glyph::Dash => el()
            .key("event-glyph-dash")
            .size(8.0, 1.5)
            .radius(2.0)
            .fill(gc),
    };
    let glyph_box = el()
        .key("event-glyph")
        .size(14.0, 14.0)
        .center()
        .child(glyph);

    let mut line = String::new();
    let mut spans = Vec::with_capacity(event.parts.len());
    for part in &event.parts {
        let start = line.len();
        line.push_str(&part.text);
        spans.push(Span::new(start, line.len()).color(role_color(event.tone, part.role)));
    }
    let base = role_color(
        event.tone,
        event.parts.first().map(|p| p.role).unwrap_or(Role::Plain),
    );
    let line_el = rich(line, spans)
        .key("event-text")
        .font(EVENT_FONT)
        .color(base)
        .nowrap()
        .truncate();

    let main = row()
        .key("event-main")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(7.0)
        .child(glyph_box)
        .child(line_el);
    let meta = text(event.meta)
        .key("event-meta")
        .font(META_FONT)
        .color(c(TEXT_META))
        .nowrap();

    let content = row()
        .key(format!("event-line-{key}"))
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .transition(Transition::offset(0.0, 4.0).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween(0.16, Easing::EASE_OUT),
            Curve::tween(0.10, Easing::EASE_IN),
        )
        .child(main)
        .child(meta);

    row()
        .key("event-bar")
        .w_full()
        .min_h(44.0)
        .px(PANEL_PAD_X)
        .py(13.0)
        .items_center()
        .fill(c(EVENT_BG))
        .border_sides([1.0, 0.0, 0.0, 0.0], c(EVENT_BORDER))
        .child(content)
}
