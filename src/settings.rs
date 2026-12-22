use std::path::{Path, PathBuf};

use crate::fixer::{SERVICE_COUNT, SERVICES};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub auto: bool,
    pub services: [bool; SERVICE_COUNT],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto: true,
            services: [true; SERVICE_COUNT],
        }
    }
}

impl Settings {
    pub fn enabled(&self, svc: usize) -> bool {
        self.services.get(svc).copied().unwrap_or(false)
    }

    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join("fix-my-embed").join("settings.json"))
    }

    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text),
            Err(_) => Self::default(),
        }
    }

    // Rename on the same filesystem to keep writes atomic.
    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, self.to_json()).is_ok() && std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str(&format!("  \"auto\": {},\n", self.auto));
        out.push_str("  \"services\": {\n");
        for (i, svc) in SERVICES.iter().enumerate() {
            let comma = if i + 1 == SERVICES.len() { "" } else { "," };
            out.push_str(&format!(
                "    \"{}\": {}{comma}\n",
                svc.id, self.services[i]
            ));
        }
        out.push_str("  }\n}\n");
        out
    }

    pub fn from_json(text: &str) -> Self {
        let Ok(document) = rune_json::parse(text) else {
            return Self::default();
        };
        let root = document.root();
        let services = root.get("services");
        Self {
            auto: root.get("auto").and_then(|v| v.as_bool()).unwrap_or(true),
            services: SERVICES.map(|svc| {
                services
                    .and_then(|s| s.get(svc.id))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true)
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_json() {
        let mut s = Settings {
            auto: false,
            ..Default::default()
        };
        s.services[2] = false;
        s.services[7] = false;
        let text = s.to_json();
        assert_eq!(Settings::from_json(&text), s);
        assert!(text.contains("\"tiktok\": false"));
        assert!(text.contains("\"auto\": false"));
        assert!(!text.contains("http"));
    }

    #[test]
    fn missing_or_broken_files_fall_back_to_defaults() {
        let missing = Path::new("Z:/definitely/not/here/settings.json");
        assert_eq!(Settings::load(missing), Settings::default());
        let parsed = Settings::from_json("not json at all, \"auto\" : \"maybe\"");
        assert_eq!(parsed, Settings::default());
        let parsed = Settings::from_json(
            "{\"auto\": false, \"services\": {\"reddit\": false, \"unknown\": false}}",
        );
        assert!(!parsed.auto);
        assert!(!parsed.services[4]);
        assert!(parsed.services[0]);
    }

    #[test]
    fn malformed_json_restores_defaults() {
        assert_eq!(
            Settings::from_json(r#"{"auto":falsehood,"services":{"reddit":false}}"#),
            Settings::default()
        );
    }

    #[test]
    fn only_read_flags_in_their_own_section() {
        let s = Settings::from_json(
            r#"{"x":false,"services":{"auto":false,"reddit":false,"x":"false"}}"#,
        );
        assert!(s.auto && s.services[0]);
        assert!(!s.services[4]);
    }

    #[test]
    fn saves_and_loads_in_a_temp_folder() {
        let dir = std::env::temp_dir().join("fix-my-embed-settings-test");
        let path = dir.join("settings.json");
        let mut s = Settings {
            auto: false,
            ..Default::default()
        };
        s.services[5] = false;
        s.save(&path);
        assert_eq!(Settings::load(&path), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
