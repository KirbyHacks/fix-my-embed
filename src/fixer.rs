use crate::icons;
use rune::Icon;

pub const SERVICE_COUNT: usize = 8;

pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub from: &'static str,
    pub host: &'static str,
    pub icon: &'static Icon,

    pub fixed_hosts: &'static [&'static str],
    pub strip: &'static [&'static str],
    pub bases: &'static [&'static str],
    pub subs: &'static [&'static str],
}

pub const SERVICES: [Service; SERVICE_COUNT] = [
    Service {
        id: "x",
        name: "X",
        from: "x.com",
        host: "fixupx.com",
        icon: &icons::X,
        fixed_hosts: &["fixupx.com", "fxtwitter.com", "vxtwitter.com", "fixvx.com"],
        strip: &["s", "t", "ref_src", "ref_url"],
        bases: &["x.com", "twitter.com"],
        subs: &["www", "mobile", "m"],
    },
    Service {
        id: "instagram",
        name: "Instagram",
        from: "instagram.com",
        host: "kkinstagram.com",
        icon: &icons::INSTAGRAM,
        fixed_hosts: &["kkinstagram.com", "ddinstagram.com", "oginstagram.com"],
        strip: &["igsh", "igshid"],
        bases: &["instagram.com"],
        subs: &["www", "m"],
    },
    Service {
        id: "tiktok",
        name: "TikTok",
        from: "tiktok.com",
        host: "tnktok.com",
        icon: &icons::TIKTOK,
        fixed_hosts: &[
            "tnktok.com",
            "vm.tnktok.com",
            "vt.tnktok.com",
            "vxtiktok.com",
            "tiktxk.com",
            "kktiktok.com",
        ],
        strip: &["_r", "_t", "is_from_webapp", "sender_device", "web_id"],
        bases: &["tiktok.com"],
        subs: &["www", "m", "vm", "vt"],
    },
    Service {
        id: "threads",
        name: "Threads",
        from: "threads.com",
        host: "fixthreads.net",
        icon: &icons::THREADS,
        fixed_hosts: &["fixthreads.net", "vxthreads.net"],
        strip: &["xmt", "slof"],
        bases: &["threads.net", "threads.com"],
        subs: &["www", "m"],
    },
    Service {
        id: "reddit",
        name: "Reddit",
        from: "reddit.com",
        host: "vxreddit.com",
        icon: &icons::REDDIT,
        fixed_hosts: &["vxreddit.com", "rxddit.com", "fxreddit.seria.moe"],
        strip: &["share_id", "ref", "ref_source", "correlation_id"],
        bases: &["reddit.com"],
        subs: &["www", "old", "new", "m", "np"],
    },
    Service {
        id: "bluesky",
        name: "Bluesky",
        from: "bsky.app",
        host: "fxbsky.app",
        icon: &icons::BLUESKY,
        fixed_hosts: &["fxbsky.app", "bskx.app"],
        strip: &[],
        bases: &["bsky.app"],
        subs: &["www"],
    },
    Service {
        id: "pixiv",
        name: "Pixiv",
        from: "pixiv.net",
        host: "phixiv.net",
        icon: &icons::PIXIV,
        fixed_hosts: &["phixiv.net"],
        strip: &[],
        bases: &["pixiv.net"],
        subs: &["www", "touch"],
    },
    Service {
        id: "facebook",
        name: "Facebook",
        from: "facebook.com",
        host: "facebed.com",
        icon: &icons::FACEBOOK,
        fixed_hosts: &["facebed.com", "facebookez.com", "fxfb.seria.moe"],
        strip: &["mibextid", "rdid", "share_url"],
        bases: &["facebook.com"],
        subs: &["www", "m", "web", "mbasic"],
    },
];

const GENERIC_SUBS: &[&str] = &[
    "www", "mobile", "m", "web", "old", "new", "np", "touch", "mbasic",
];

const TRACKING_ANY: &[&str] = &[
    "fbclid",
    "gclid",
    "igsh",
    "igshid",
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "utm_name",
];

pub fn match_service(host: &str) -> Option<usize> {
    SERVICES.iter().position(|svc| {
        svc.bases.iter().any(|base| {
            if host == *base {
                return true;
            }
            host.strip_suffix(base)
                .and_then(|head| head.strip_suffix('.'))
                .is_some_and(|prefix| svc.subs.contains(&prefix))
        })
    })
}

fn display_from_host(host: &str) -> &str {
    match host.split_once('.') {
        Some((sub, rest)) if GENERIC_SUBS.contains(&sub) && rest.contains('.') => rest,
        _ => host,
    }
}

fn output_host(svc: &Service, host: &str) -> &'static str {
    match host {
        "vm.tiktok.com" => "vm.tnktok.com",
        "vt.tiktok.com" => "vt.tnktok.com",
        _ => svc.host,
    }
}

struct Parts<'a> {
    host: String,
    path: &'a str,
    query: Option<&'a str>,
    hash: Option<&'a str>,
}

enum UrlError {
    NotUrl,
    Unsupported,
}

fn split_url(t: &str) -> Result<Parts<'_>, UrlError> {
    // The query may contain another URL.
    let (rest, default_port) = match t.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => (rest, "80"),
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => (rest, "443"),
        Some((scheme, _)) if !scheme.contains(['/', '?', '#']) => {
            return Err(UrlError::Unsupported);
        }
        _ => (t, "443"),
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let mut authority = &rest[..end];
    let tail = &rest[end..];
    if authority.is_empty() {
        return Err(UrlError::NotUrl);
    }
    if authority.contains('@') {
        return Err(UrlError::Unsupported);
    }
    if let Some((host_part, port)) = authority.rsplit_once(':') {
        if !port.is_empty() && port != default_port {
            if port.bytes().all(|b| b.is_ascii_digit()) {
                return Err(UrlError::Unsupported);
            }
            return Err(UrlError::NotUrl);
        }
        authority = host_part;
    }
    let host = authority
        .strip_suffix('.')
        .unwrap_or(authority)
        .to_ascii_lowercase();
    if host.is_empty() || !host.contains('.') || host.starts_with('.') || host.contains("..") {
        return Err(UrlError::NotUrl);
    }
    let (before_hash, hash) = match tail.find('#') {
        Some(i) => (&tail[..i], Some(&tail[i..])),
        None => (tail, None),
    };
    let (path, query) = match before_hash.find('?') {
        Some(i) => (&before_hash[..i], Some(&before_hash[i + 1..])),
        None => (before_hash, None),
    };
    Ok(Parts {
        host,
        path,
        query,
        hash,
    })
}

fn append_query(url: &mut String, q: &str, svc: &Service) {
    let mut separator = '?';
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let key = decode_form_key(pair.split('=').next().unwrap_or(pair));
        if key.starts_with("utm_")
            || TRACKING_ANY.contains(&key.as_str())
            || svc.strip.contains(&key.as_str())
        {
            continue;
        }
        url.push(separator);
        url.push_str(pair);
        separator = '&';
    }
}

// Decode keys for matching, but preserve the original query pairs.
fn decode_form_key(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                match (hi, lo) {
                    (Some(hi), Some(lo)) => {
                        out.push((hi * 16 + lo) as u8);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_ascii_lowercase()
}

fn single_link(raw: &str) -> Result<Parts<'_>, UrlError> {
    let text = raw.trim();
    let link = match text.as_bytes() {
        [b'<', .., b'>'] | [b'"', .., b'"'] | [b'\'', .., b'\''] => text[1..text.len() - 1].trim(),
        _ => text,
    };
    if link.is_empty() || link.chars().any(char::is_whitespace) {
        return Err(UrlError::NotUrl);
    }
    split_url(link)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Fix,
    Hint,
    Muted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Check,
    Dash,
    Svc(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Plain,
    Host,
    Arrow,
    To,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub role: Role,
    pub text: String,
}

impl Part {
    fn new(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            text: text.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub tone: Tone,
    pub glyph: Glyph,
    pub parts: Vec<Part>,
    pub meta: &'static str,
    pub tip: String,
}

#[cfg(test)]
impl Event {
    pub fn plain_text(&self) -> String {
        self.parts.iter().map(|p| p.text.as_str()).collect()
    }
}

fn ev_fix(from: &str, to: &str) -> Event {
    Event {
        tone: Tone::Fix,
        glyph: Glyph::Check,
        parts: vec![
            Part::new(Role::Host, from),
            Part::new(Role::Arrow, " → "),
            Part::new(Role::To, to),
        ],
        meta: "now",
        tip: format!("fixed {from} → {to}"),
    }
}

fn ev_already(host: &str) -> Event {
    Event {
        tone: Tone::Fix,
        glyph: Glyph::Check,
        parts: vec![
            Part::new(Role::Plain, "already "),
            Part::new(Role::Host, host),
        ],
        meta: "no change",
        tip: format!("already fixed · {host}"),
    }
}

fn ev_skip(parts: Vec<Part>, meta: &'static str, tip: Option<String>) -> Event {
    let tip = tip.unwrap_or_else(|| {
        let line: String = parts.iter().map(|p| p.text.as_str()).collect();
        format!("{line} · {meta}")
    });
    Event {
        tone: Tone::Muted,
        glyph: Glyph::Dash,
        parts,
        meta,
        tip,
    }
}

pub fn ev_hint(svc: usize, enabled: bool) -> Event {
    let Some(s) = SERVICES.get(svc) else {
        return ev_idle(enabled);
    };
    Event {
        tone: if enabled { Tone::Hint } else { Tone::Muted },
        glyph: Glyph::Svc(svc),
        parts: vec![
            Part::new(Role::Host, s.from),
            Part::new(Role::Arrow, " → "),
            Part::new(Role::To, s.host),
        ],
        meta: if enabled { "allowed" } else { "off" },
        tip: format!("{} → {}", s.from, s.host),
    }
}

pub fn ev_idle(auto: bool) -> Event {
    if auto {
        Event {
            tone: Tone::Muted,
            glyph: Glyph::Dash,
            parts: vec![Part::new(Role::Plain, "watching clipboard")],
            meta: "on",
            tip: "fix my embed · watching clipboard".to_owned(),
        }
    } else {
        ev_skip(
            vec![Part::new(Role::Plain, "paused")],
            "auto off",
            Some("paused · auto off".to_owned()),
        )
    }
}

pub struct CopyResult {
    pub replacement: Option<String>,
    pub event: Event,
}

impl CopyResult {
    fn unchanged(event: Event) -> Self {
        Self {
            replacement: None,
            event,
        }
    }
}

fn paused(host: Option<&str>) -> CopyResult {
    let parts = match host {
        Some(name) => vec![
            Part::new(Role::Host, name),
            Part::new(Role::Plain, " left as is"),
        ],
        None => vec![Part::new(Role::Plain, "clipboard left as is")],
    };
    CopyResult::unchanged(ev_skip(
        parts,
        "auto off",
        Some("left as is · auto off".into()),
    ))
}

fn unsupported(host: &str) -> CopyResult {
    CopyResult::unchanged(ev_skip(
        vec![
            Part::new(Role::Host, host),
            Part::new(Role::Plain, " isn't supported"),
        ],
        "left as is",
        None,
    ))
}

pub fn handle_copy(raw: &str, settings: &crate::settings::Settings) -> CopyResult {
    let link = match single_link(raw) {
        Ok(link) => link,
        Err(UrlError::NotUrl) if !settings.auto => return paused(None),
        Err(UrlError::Unsupported) if !settings.auto => return paused(Some("this link")),
        Err(UrlError::Unsupported) => return unsupported("this link"),
        Err(UrlError::NotUrl) => {
            return CopyResult::unchanged(ev_skip(
                vec![Part::new(Role::Plain, "copied text left alone")],
                "not one link",
                None,
            ));
        }
    };
    let host = link.host.as_str();
    let bare = host.strip_prefix("www.").unwrap_or(host);
    let service = match_service(host);
    let from = if service.is_some() {
        display_from_host(host)
    } else {
        bare
    };
    if !settings.auto {
        return paused(Some(from));
    }
    if SERVICES.iter().any(|s| s.fixed_hosts.contains(&bare)) {
        return CopyResult::unchanged(ev_already(bare));
    }
    let Some(idx) = service else {
        return unsupported(bare);
    };
    if !settings.enabled(idx) {
        return CopyResult::unchanged(ev_skip(
            vec![
                Part::new(Role::Host, from),
                Part::new(Role::Plain, " left as is"),
            ],
            "service off",
            None,
        ));
    }

    let svc = &SERVICES[idx];
    let to = output_host(svc, host);
    let mut url = String::with_capacity(raw.len() + 16);
    url.push_str("https://");
    url.push_str(to);
    url.push_str(if link.path.is_empty() { "/" } else { link.path });
    if let Some(query) = link.query {
        append_query(&mut url, query, svc);
    }
    if let Some(fragment) = link.hash {
        url.push_str(fragment);
    }
    CopyResult {
        replacement: Some(url),
        event: ev_fix(from, to),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn fix(raw: &str) -> CopyResult {
        handle_copy(raw, &Settings::default())
    }

    #[test]
    fn nested_url_in_query_preserves_the_outer_link() {
        assert_eq!(
            fixed_url("'x.com/a?next=https://example.org/b&s=20#p'"),
            "https://fixupx.com/a?next=https://example.org/b#p"
        );
    }

    fn fixed_url(raw: &str) -> String {
        let r = fix(raw);
        assert!(
            r.replacement.is_some(),
            "expected a rewrite for {raw:?}, got {:?}",
            r.event
        );
        r.replacement.unwrap()
    }

    fn with_services(off: &[usize]) -> Settings {
        let mut s = Settings::default();
        for &i in off {
            s.services[i] = false;
        }
        s
    }

    #[test]
    fn rewrites_x_links_and_drops_tracking() {
        let r = fix("https://x.com/jack/status/20?s=20");
        assert!(r.replacement.is_some());
        assert_eq!(
            r.replacement.as_deref(),
            Some("https://fixupx.com/jack/status/20")
        );
        assert_eq!(r.event.parts[0].text, "x.com");
        assert_eq!(r.event.parts[2].text, "fixupx.com");
        assert_eq!(r.event.meta, "now");
    }

    #[test]
    fn x_variants() {
        assert_eq!(
            fixed_url("https://twitter.com/jack/status/20?s=20&t=abc"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("https://www.x.com/jack/status/20"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("https://mobile.twitter.com/jack/status/20?ref_src=twsrc&ref_url=x"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("https://x.com/jack/status/20?lang=en&s=20"),
            "https://fixupx.com/jack/status/20?lang=en"
        );
        assert_eq!(
            fixed_url("https://x.com/jack/status/20?utm_source=a&utm_campaign=b"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("https://X.COM/Jack/Status/20?s=20#frag"),
            "https://fixupx.com/Jack/Status/20#frag"
        );
    }

    #[test]
    fn all_services_rewrite() {
        assert_eq!(
            fixed_url("https://www.instagram.com/p/DIUyA1DTBf9/?igsh=abc123"),
            "https://kkinstagram.com/p/DIUyA1DTBf9/"
        );
        assert_eq!(
            fixed_url(
                "https://www.tiktok.com/@etymologynerd/video/7337334729865284907?_t=8xYz&_r=1"
            ),
            "https://tnktok.com/@etymologynerd/video/7337334729865284907"
        );
        assert_eq!(
            fixed_url("https://www.threads.com/@zuck/post/C9xYzAbC?xmt=AQG123"),
            "https://fixthreads.net/@zuck/post/C9xYzAbC"
        );
        assert_eq!(
            fixed_url(
                "https://www.reddit.com/r/rust/comments/1abcde/some_title/?share_id=xyz&utm_source=share"
            ),
            "https://vxreddit.com/r/rust/comments/1abcde/some_title/"
        );
        assert_eq!(
            fixed_url("https://bsky.app/profile/bsky.app/post/3kinbcd4ks22a"),
            "https://fxbsky.app/profile/bsky.app/post/3kinbcd4ks22a"
        );
        assert_eq!(
            fixed_url("https://www.pixiv.net/en/artworks/12345678"),
            "https://phixiv.net/en/artworks/12345678"
        );
        assert_eq!(
            fixed_url("https://www.facebook.com/share/v/1AbCdEf/?mibextid=abc"),
            "https://facebed.com/share/v/1AbCdEf/"
        );
    }

    #[test]
    fn service_specific_hosts_and_params() {
        let r = fix("https://vm.tiktok.com/ZM8abc/?_r=1&foo=1");
        assert_eq!(
            r.replacement.as_deref(),
            Some("https://vm.tnktok.com/ZM8abc/?foo=1")
        );
        assert_eq!(r.event.parts[0].text, "vm.tiktok.com");
        assert_eq!(r.event.parts[2].text, "vm.tnktok.com");
        let r = fix("https://vt.tiktok.com/ZS123/");
        assert_eq!(
            r.replacement.as_deref(),
            Some("https://vt.tnktok.com/ZS123/")
        );
        assert_eq!(r.event.parts[2].text, "vt.tnktok.com");
        assert_eq!(
            fixed_url("https://www.tiktok.com/t/ZT123/?is_from_webapp=1&sender_device=pc"),
            "https://tnktok.com/t/ZT123/"
        );
        assert_eq!(
            fixed_url(
                "https://old.reddit.com/r/rust/comments/1abcde/x/?ref=share&ref_source=link&correlation_id=9"
            ),
            "https://vxreddit.com/r/rust/comments/1abcde/x/"
        );
        assert_eq!(
            fixed_url("https://m.threads.net/@zuck/post/abc?slof=1"),
            "https://fixthreads.net/@zuck/post/abc"
        );
        assert_eq!(
            fixed_url("https://m.facebook.com/story.php?story_fbid=1&id=2&rdid=abc&share_url=xyz"),
            "https://facebed.com/story.php?story_fbid=1&id=2"
        );
        let r = fix("https://old.reddit.com/r/rust/");
        assert_eq!(r.event.parts[0].text, "reddit.com");
        let r = fix("https://threads.net/@zuck/post/abc");
        assert_eq!(r.event.parts[0].text, "threads.net");
    }

    #[test]
    fn already_fixed_hosts_are_no_ops() {
        for (raw, host) in [
            ("https://fixupx.com/jack/status/20", "fixupx.com"),
            ("https://www.fxtwitter.com/jack/status/20", "fxtwitter.com"),
            ("https://vxtwitter.com/jack/status/20", "vxtwitter.com"),
            ("https://kkinstagram.com/p/abc/", "kkinstagram.com"),
            ("https://vm.tnktok.com/ZM8abc/", "vm.tnktok.com"),
            ("https://fixthreads.net/@zuck/post/abc", "fixthreads.net"),
            ("https://vxreddit.com/r/rust/", "vxreddit.com"),
            ("https://fxbsky.app/profile/a/post/b", "fxbsky.app"),
            ("https://phixiv.net/en/artworks/1", "phixiv.net"),
            ("https://facebed.com/share/v/1", "facebed.com"),
        ] {
            let r = fix(raw);
            assert!(r.replacement.is_none(), "{raw} must not be rewritten");

            assert_eq!(r.event.meta, "no change");
            assert_eq!(r.event.tone, Tone::Fix);
            assert_eq!(r.event.glyph, Glyph::Check);
            assert_eq!(r.event.plain_text(), format!("already {host}"));
            assert_eq!(r.event.parts[1].text, host);
        }
    }

    #[test]
    fn text_that_is_not_one_link_is_left_alone() {
        for raw in [
            "New drop: https://x.com/jack/status/20?s=20 and https://www.instagram.com/p/DIUyA1DTBf9/?igsh=abc123",
            "just some words",
            "hello",
            "one two",
            "  ",
            "line1\nhttps://x.com/a",
        ] {
            let r = fix(raw);
            assert!(r.replacement.is_none(), "{raw:?}");

            assert_eq!(r.event.tone, Tone::Muted);
            assert_eq!(r.event.glyph, Glyph::Dash);
        }
        let r = fix("New drop: https://x.com/a and https://y.com/b");
        assert_eq!(r.event.meta, "not one link");
        assert_eq!(r.event.plain_text(), "copied text left alone");
    }

    #[test]
    fn wrapped_and_bare_links() {
        assert_eq!(
            fixed_url("<https://x.com/jack/status/20?s=20>"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("  \"https://x.com/jack/status/20?s=20\"  "),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("'https://x.com/jack/status/20?s=20'"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("x.com/jack/status/20?s=20"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(
            fixed_url("HTTPS://X.COM/jack/status/20?s=20"),
            "https://fixupx.com/jack/status/20"
        );
        assert_eq!(fixed_url("https://x.com"), "https://fixupx.com/");
        assert_eq!(
            fixed_url("https://x.com?s=20"),
            "https://fixupx.com/?".trim_end_matches('?')
        );
    }

    #[test]
    fn unsupported_links() {
        let r = fix("https://example.com/article/embed-guide?id=42");
        assert!(r.replacement.is_none());

        assert_eq!(r.event.plain_text(), "example.com isn't supported");
        assert_eq!(r.event.meta, "left as is");
        assert_eq!(r.event.parts[0].text, "example.com");

        let r = fix("https://www.example.com/x");
        assert_eq!(r.event.parts[0].text, "example.com");

        for raw in [
            "ftp://x.com/a",
            "https://x.com:8080/a",
            "https://user:pass@x.com/a",
            "mailto:foo@bar.com",
        ] {
            let r = fix(raw);
            assert!(r.replacement.is_none());

            assert_eq!(r.event.parts[0].text, "this link");
            assert_eq!(r.event.plain_text(), "this link isn't supported");
        }
    }

    #[test]
    fn disabled_service_leaves_link_alone() {
        let s = with_services(&[1]);
        let raw = "https://www.instagram.com/p/DIUyA1DTBf9/?igsh=abc123";
        let r = handle_copy(raw, &s);
        assert!(r.replacement.is_none());

        assert_eq!(r.event.tone, Tone::Muted);
        assert_eq!(r.event.plain_text(), "instagram.com left as is");
        assert_eq!(r.event.meta, "service off");
        let ok = handle_copy("https://x.com/jack/status/20?s=20", &s);
        assert!(ok.replacement.is_some());
    }

    #[test]
    fn auto_off_leaves_everything_alone() {
        let s = Settings {
            auto: false,
            ..Default::default()
        };
        let r = handle_copy("https://x.com/jack/status/20?s=20", &s);
        assert!(r.replacement.is_none());

        assert_eq!(r.event.plain_text(), "x.com left as is");
        assert_eq!(r.event.meta, "auto off");

        let r = handle_copy("https://example.com/x", &s);
        assert_eq!(r.event.plain_text(), "example.com left as is");
        assert_eq!(r.event.meta, "auto off");

        let r = handle_copy("hello world", &s);
        assert_eq!(r.event.plain_text(), "clipboard left as is");
        assert_eq!(r.event.meta, "auto off");
    }

    #[test]
    fn hints_and_idle() {
        let h = ev_hint(0, true);
        assert_eq!(h.tone, Tone::Hint);
        assert_eq!(h.glyph, Glyph::Svc(0));
        assert_eq!(h.plain_text(), "x.com → fixupx.com");
        assert_eq!(h.meta, "allowed");
        let h = ev_hint(2, false);
        assert_eq!(h.tone, Tone::Muted);
        assert_eq!(h.meta, "off");
        assert_eq!(h.plain_text(), "tiktok.com → tnktok.com");
        let i = ev_idle(true);
        assert_eq!(i.plain_text(), "watching clipboard");
        assert_eq!(i.meta, "on");
        let i = ev_idle(false);
        assert_eq!(i.meta, "auto off");
    }

    #[test]
    fn service_table_matches_settings_order() {
        let ids: Vec<&str> = SERVICES.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "x",
                "instagram",
                "tiktok",
                "threads",
                "reddit",
                "bluesky",
                "pixiv",
                "facebook"
            ]
        );
    }

    #[test]
    fn service_hosts_and_rewrite_targets() {
        let expected: [(&str, &str, &[&str], &[&str]); 8] = [
            (
                "fixupx.com",
                "x.com",
                &["s", "t", "ref_src", "ref_url"],
                &["www", "mobile", "m"],
            ),
            (
                "kkinstagram.com",
                "instagram.com",
                &["igsh", "igshid"],
                &["www", "m"],
            ),
            (
                "tnktok.com",
                "tiktok.com",
                &["_r", "_t", "is_from_webapp", "sender_device", "web_id"],
                &["www", "m", "vm", "vt"],
            ),
            (
                "fixthreads.net",
                "threads.com",
                &["xmt", "slof"],
                &["www", "m"],
            ),
            (
                "vxreddit.com",
                "reddit.com",
                &["share_id", "ref", "ref_source", "correlation_id"],
                &["www", "old", "new", "m", "np"],
            ),
            ("fxbsky.app", "bsky.app", &[], &["www"]),
            ("phixiv.net", "pixiv.net", &[], &["www", "touch"]),
            (
                "facebed.com",
                "facebook.com",
                &["mibextid", "rdid", "share_url"],
                &["www", "m", "web", "mbasic"],
            ),
        ];
        for (svc, (host, from, strip, subs)) in SERVICES.iter().zip(expected) {
            assert_eq!(svc.host, host, "{}", svc.id);
            assert_eq!(svc.from, from, "{}", svc.id);
            assert_eq!(svc.strip, strip, "{}", svc.id);
            assert_eq!(svc.subs, subs, "{}", svc.id);
            assert!(
                svc.fixed_hosts.contains(&host),
                "{} accepts its own fixed host",
                svc.id
            );
        }
        for alias in [
            "fxtwitter.com",
            "vxtwitter.com",
            "fixvx.com",
            "ddinstagram.com",
            "vxtiktok.com",
            "rxddit.com",
            "bskx.app",
            "facebookez.com",
        ] {
            let url = format!("https://{alias}/a");
            let r = fix(&url);
            assert!(r.replacement.is_none(), "{alias} is already an embed host");
            assert_eq!(r.event.meta, "no change", "{alias}");
        }
    }

    #[test]
    fn non_http_scheme_with_non_ascii_does_not_panic() {
        for raw in ["ftp://é", "file://é", "custom://ü"] {
            let r = fix(raw);
            assert!(r.replacement.is_none(), "{raw} is not rewritten");

            assert_eq!(r.event.meta, "left as is");
            assert_eq!(r.event.parts[0].text, "this link");
        }
    }

    #[test]
    fn strips_default_ports_only() {
        assert_eq!(fixed_url("https://x.com:443/a"), "https://fixupx.com/a");
        assert_eq!(fixed_url("http://x.com:80/a"), "https://fixupx.com/a");
        assert_eq!(fixed_url("https://x.com:/a"), "https://fixupx.com/a");
        assert_eq!(
            fixed_url("X.COM:443/status/1?s=20"),
            "https://fixupx.com/status/1"
        );
        for raw in [
            "https://x.com:8443/a",
            "https://x.com:80/a",
            "http://x.com:443/a",
            "x.com:80/a",
        ] {
            let r = fix(raw);
            assert!(
                r.replacement.is_none(),
                "{raw} keeps its non-default or mismatched port"
            );
            assert_eq!(r.event.parts[0].text, "this link", "{raw}");
        }
    }

    #[test]
    fn percent_encoded_tracking_keys_are_dropped() {
        assert_eq!(
            fixed_url("https://x.com/a?utm%5Fsource=share&keep=1"),
            "https://fixupx.com/a?keep=1"
        );
        assert_eq!(
            fixed_url("https://www.instagram.com/p/x/?%69gsh=abc&keep=2"),
            "https://kkinstagram.com/p/x/?keep=2"
        );
        assert_eq!(
            fixed_url("https://x.com/a?keep=a%20b&flag"),
            "https://fixupx.com/a?keep=a%20b&flag"
        );
    }

    #[test]
    fn auto_off_wins_over_disabled_service() {
        let mut s = Settings {
            auto: false,
            ..Default::default()
        };
        s.services[1] = false;
        let r = handle_copy("https://www.instagram.com/p/x/?igsh=abc", &s);
        assert!(r.replacement.is_none());
        assert_eq!(r.event.meta, "auto off");
        assert_eq!(r.event.plain_text(), "instagram.com left as is");
    }

    #[test]
    fn already_fixed_host_ignores_tracking_query() {
        let r = fix("https://fixupx.com/a?s=1&utm_source=x");
        assert!(r.replacement.is_none());
        assert_eq!(r.event.meta, "no change");
        assert_eq!(r.event.plain_text(), "already fixupx.com");
        let r = fix("https://www.fixupx.com/a");
        assert!(r.replacement.is_none());
        assert_eq!(r.event.plain_text(), "already fixupx.com");
    }

    #[test]
    fn hint_with_unknown_index_falls_back_safely() {
        let h = ev_hint(99, true);
        assert_eq!(h.plain_text(), "watching clipboard");
    }
}
