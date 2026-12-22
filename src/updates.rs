use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use rune::AppHandle;
use semver::Version;

use crate::State;

const RELEASES: &str = "https://github.com/KirbyHacks/fix-my-embed/releases";
const KEY: &str = include_str!("../docs/updates.pub");
const MAX_BYTES: u64 = 64 * 1024 * 1024;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug)]
pub struct Offer {
    pub version: Version,
    file: String,
    hash: String,
    target: Target,
}

#[derive(Clone, Debug)]
enum Target {
    Binary(PathBuf),
    #[cfg(target_os = "linux")]
    AppImage(PathBuf),
    #[cfg(target_os = "linux")]
    Debian,
    #[cfg(target_os = "linux")]
    Arch,
}

impl Target {
    fn detect() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        #[cfg(target_os = "linux")]
        {
            if let Some(dir) = std::env::var_os("APPDIR")
                && exe.starts_with(dir)
            {
                return Some(Self::AppImage(std::env::var_os("APPIMAGE")?.into()));
            }
            if exe == Path::new("/usr/bin/fix-my-embed") {
                if Path::new("/var/lib/dpkg/info/fix-my-embed.list").exists() {
                    return Some(Self::Debian);
                }
                if Command::new("/usr/bin/pacman")
                    .args(["-Qq", "fix-my-embed"])
                    .output()
                    .is_ok_and(|out| out.status.success())
                {
                    return Some(Self::Arch);
                }
                return None;
            }
        }
        Some(Self::Binary(exe))
    }

    fn filename(&self, _version: &Version) -> String {
        match self {
            Self::Binary(_) if cfg!(windows) => "fix-my-embed.exe".into(),
            Self::Binary(_) => "fix-my-embed-linux-x86_64.bin".into(),
            #[cfg(target_os = "linux")]
            Self::AppImage(_) => "fix-my-embed-linux-x86_64.AppImage".into(),
            #[cfg(target_os = "linux")]
            Self::Debian => format!("fix-my-embed_{_version}_amd64.deb"),
            #[cfg(target_os = "linux")]
            Self::Arch => format!("fix-my-embed-{_version}-1-x86_64.pkg.tar.zst"),
        }
    }
}

fn download(url: &str, path: &Path, limit: u64) -> Result<()> {
    #[cfg(windows)]
    let mut curl = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            PathBuf::from(std::env::var_os("SystemRoot").ok_or("SystemRoot")?)
                .join("System32/curl.exe"),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut curl = Command::new("/usr/bin/curl");
    let status = curl
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            if limit == MAX_BYTES { "180" } else { "25" },
            "--max-filesize",
        ])
        .arg(limit.to_string())
        .arg(url)
        .stdin(Stdio::null())
        .stdout(File::create_new(path)?)
        .status()?;
    if !status.success() || path.metadata()?.len() > limit {
        return Err("Download failed".into());
    }
    Ok(())
}

fn is_upgrade(version: &Version, current: &Version) -> bool {
    version.pre.is_empty() && version.build.is_empty() && version.cmp_precedence(current).is_gt()
}

fn parse_offer(
    key: &str,
    bytes: &[u8],
    signature: &str,
    current: &Version,
    target: Target,
) -> Result<Option<Offer>> {
    PublicKey::decode(key)?.verify(bytes, &Signature::decode(signature)?, false)?;
    let doc = rune_json::parse(std::str::from_utf8(bytes)?)?;
    let root = doc.root();
    let version = Version::parse(
        root.get("version")
            .and_then(|v| v.as_str())
            .ok_or("Missing version")?,
    )?;
    if !is_upgrade(&version, current) {
        return Ok(None);
    }
    let file = target.filename(&version);
    let hash = root
        .get("sha256")
        .and_then(|m| m.get(&file))
        .and_then(|v| v.as_str())
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Missing digest")?;
    Ok(Some(Offer {
        version,
        file,
        hash: hash.into(),
        target,
    }))
}

fn check() -> Result<Option<Offer>> {
    let Some(target) = Target::detect() else {
        return Ok(None);
    };
    let dir = tempfile::tempdir()?;
    for name in ["updates.json", "updates.json.minisig"] {
        download(
            &format!("{RELEASES}/latest/download/{name}"),
            &dir.path().join(name),
            16384,
        )?;
    }
    parse_offer(
        KEY,
        &fs::read(dir.path().join("updates.json"))?,
        &fs::read_to_string(dir.path().join("updates.json.minisig"))?,
        &Version::parse(env!("CARGO_PKG_VERSION"))?,
        target,
    )
}

fn verify_file(path: &Path, expected: &str) -> Result<()> {
    let mut file = File::open(path)?;
    let mut hash = rune_sha::Sha256::new();
    let mut buf = [0; 32768];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if rune_sha::hex_lower(&hash.finalize()) != expected {
        return Err("Wrong SHA-256".into());
    }
    Ok(())
}

fn apply(offer: &Offer) -> Result<()> {
    let target = &offer.target;
    let dir = match target {
        Target::Binary(path) => tempfile::tempdir_in(path.parent().ok_or("Missing directory")?)?,
        #[cfg(target_os = "linux")]
        Target::AppImage(path) => tempfile::tempdir_in(path.parent().ok_or("Missing directory")?)?,
        #[cfg(target_os = "linux")]
        Target::Debian | Target::Arch => tempfile::tempdir()?,
    };
    let file = dir.path().join(&offer.file);
    // Pin the version so a new release during the download cannot change the target.
    download(
        &format!("{RELEASES}/download/v{}/{}", offer.version, offer.file),
        &file,
        MAX_BYTES,
    )?;
    verify_file(&file, &offer.hash)?;

    #[cfg(windows)]
    let program = {
        let Target::Binary(exe) = target;
        let backup = dir.path().join("previous.exe");
        fs::copy(exe, &backup)?;
        if let Err(e) = self_replace::self_replace(&file) {
            if !exe.exists() {
                fs::rename(backup, exe)?;
            }
            return Err(e.into());
        }
        exe.clone()
    };

    #[cfg(target_os = "linux")]
    let program = match target {
        Target::AppImage(path) | Target::Binary(path) => {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
            fs::rename(&file, path)?;
            path.clone()
        }
        Target::Debian | Target::Arch => {
            let mut cmd = Command::new("/usr/bin/pkexec");
            if matches!(target, Target::Debian) {
                cmd.args(["/usr/bin/apt-get", "install", "--no-remove", "-y"]);
            } else {
                cmd.args(["/usr/bin/pacman", "-U", "--noconfirm"]);
            }
            if !cmd.arg(file).status()?.success() {
                return Err("Package installation cancelled or failed".into());
            }
            PathBuf::from("/usr/bin/fix-my-embed")
        }
    };
    let mut launch = Command::new(program);
    #[cfg(target_os = "linux")]
    if matches!(target, Target::AppImage(_)) {
        launch
            .env_remove("APPIMAGE")
            .env_remove("APPDIR")
            .env_remove("LD_LIBRARY_PATH");
    }
    launch
        .arg("--updated")
        .env("RUNE_RELAUNCH_AFTER", std::process::id().to_string())
        .spawn()?;
    Ok(())
}

#[derive(Default)]
pub enum Status {
    #[default]
    Idle,
    Available(Offer),
    Installing,
    Failed(Offer),
}

pub fn schedule(app: AppHandle<State>) {
    if cfg!(debug_assertions)
        || !cfg!(target_arch = "x86_64")
        || std::env::var_os("FME_NO_UPDATE").is_some()
    {
        return;
    }
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(15));
        loop {
            if let Ok(Some(offer)) = check() {
                app.update(move |s, _| {
                    if !matches!(s.update, Status::Installing) {
                        s.update = Status::Available(offer);
                    }
                });
            }
            thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

pub fn install(s: &mut State, _: &mut rune::Tx) {
    let Some(app) = s.app.clone() else { return };
    let (Status::Available(offer) | Status::Failed(offer)) = &s.update else {
        return;
    };
    let offer = offer.clone();
    s.update = Status::Installing;
    thread::spawn(move || match apply(&offer) {
        Ok(()) => app.quit(),
        Err(e) => {
            eprintln!("Update failed: {e}");
            app.update(move |s, _| s.update = Status::Failed(offer));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEST_KEY: &str = "untrusted comment: minisign public key 2F5A9111172A1BF2\nRWTyGyoXEZFaL9P8eg08CWgaUSkBgGFFqjQBxq79zHzm84RvH16nV4dH";
    const DATA: &[u8] = br#"{"version":"1.2.3","sha256":{"fix-my-embed.exe":"a90cf3d2530d7534a9362a75f4451004f898b756d1d945a32b6ef895ff15ccff","fix-my-embed-linux-x86_64.bin":"a90cf3d2530d7534a9362a75f4451004f898b756d1d945a32b6ef895ff15ccff"}}"#;
    const SIGNATURE: &str = "untrusted comment: signature from minisign secret key\nRUTyGyoXEZFaLz7yN70gSP+VPwTMG/cZBUEwBA1yms+s3yufHOVekILfXyb/I0ECvI0geRMsaaCIEb10FFvnqE22O1TXVvw5hQw=\ntrusted comment: test\nqIZc5asxDVgCNVQUWm6/f4olSh1YliB8kiLDS4FUnlWKxNWkzvzUC7CRcWnGcdXRuKnfYA1CN/5RvDX/1yVSDQ==";

    fn binary() -> Target {
        Target::Binary("fix-my-embed".into())
    }

    #[test]
    fn accepts_only_newer_stable_versions() {
        let current = Version::new(1, 2, 2);
        let offer = parse_offer(TEST_KEY, DATA, SIGNATURE, &current, binary())
            .unwrap()
            .unwrap();
        assert_eq!(offer.version, Version::new(1, 2, 3));
        for version in [Version::new(1, 2, 3), Version::new(1, 2, 10)] {
            assert!(
                parse_offer(TEST_KEY, DATA, SIGNATURE, &version, binary())
                    .unwrap()
                    .is_none()
            );
        }
        for tag in ["1.3.0-beta.2", "1.3.0+local"] {
            assert!(!is_upgrade(&Version::parse(tag).unwrap(), &current));
        }
    }

    #[test]
    fn rejects_modified_or_foreign_manifests() {
        let current = Version::new(1, 0, 0);
        PublicKey::decode(KEY).unwrap();
        assert!(parse_offer(KEY, DATA, SIGNATURE, &current, binary()).is_err());
        let mut modified = DATA.to_vec();
        modified.push(b' ');
        assert!(parse_offer(TEST_KEY, &modified, SIGNATURE, &current, binary()).is_err());
    }

    #[test]
    fn verifies_payload_before_installing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("download");
        let offer = parse_offer(TEST_KEY, DATA, SIGNATURE, &Version::new(1, 0, 0), binary())
            .unwrap()
            .unwrap();
        fs::write(&path, b"release test").unwrap();
        verify_file(&path, &offer.hash).unwrap();
        fs::write(&path, b"release tampered").unwrap();
        assert!(verify_file(&path, &offer.hash).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn package_names_match_the_release() {
        let v = Version::new(2, 3, 4);
        assert_eq!(
            Target::Arch.filename(&v),
            "fix-my-embed-2.3.4-1-x86_64.pkg.tar.zst"
        );
        assert_eq!(Target::Debian.filename(&v), "fix-my-embed_2.3.4_amd64.deb");
        assert!(
            parse_offer(
                TEST_KEY,
                DATA,
                SIGNATURE,
                &Version::new(1, 0, 0),
                Target::Arch
            )
            .is_err()
        );
    }

    #[test]
    fn update_action_fits_beside_the_title() {
        let offer = parse_offer(TEST_KEY, DATA, SIGNATURE, &Version::new(1, 0, 0), binary())
            .unwrap()
            .unwrap();
        let mut rt = crate::tests::runtime(State {
            update: Status::Available(offer),
            ..State::default()
        });
        let button = rt.presented("update").unwrap().0;
        let switch = rt.presented("switch").unwrap().0;
        assert!(button[2] > 40.0 && button[0] + button[2] < switch[0]);
        rt.update(|s, _| s.update = Status::Idle);
        rt.frame(0.3);
        assert!(rt.find("update").is_none());
    }
}
