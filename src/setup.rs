use std::path::Path;
use std::process::Command;

use rune::{MessageButton, MessageDialog};
use rune_update::win_install::{self, ProductSpec};

use super::{APP_ID, APP_NAME, Settings};

const EXE: &str = "fix-my-embed.exe";
const TITLE: &str = "Instalar fix my embed";

pub fn handle_launch() -> bool {
    let mut product = ProductSpec::new(APP_NAME, APP_ID, EXE, env!("CARGO_PKG_VERSION"))
        .with_shortcut_basename(APP_NAME)
        .with_scheme("");
    product.publisher = "rLow".into();

    let arg = std::env::args_os().nth(1);
    if arg.as_deref() == Some("--updated".as_ref()) {
        if let Ok(exe) = std::env::current_exe()
            && let Some(root) = exe.parent()
        {
            let _ = win_install::refresh(&product, root);
        }
        return false;
    }
    if arg.is_none()
        && let Ok(exe) = std::env::current_exe()
    {
        match win_install::read_overlay_from_path(&exe) {
            Ok(None) => return false,
            Ok(Some(_)) => {
                if let Err(error) = install(&exe, &product) {
                    MessageDialog::error(error).title(TITLE).show();
                }
                return true;
            }
            Err(error) => {
                MessageDialog::error(error).title(TITLE).show();
                return true;
            }
        }
    }

    if arg.as_deref() == Some("--uninstall".as_ref())
        && let Some(root) = win_install::installed_root(&product)
        && std::env::current_exe().is_ok_and(|exe| exe == root.join(EXE))
        && let Some(programs) = win_install::folders::programs()
    {
        let _ = set_startup(&programs, false);
    }

    win_install::run_if_asked_with_product(
        move || Some(product),
        || Settings::config_path().and_then(|p| p.parent().map(Path::to_path_buf)),
    );
    false
}

fn install(setup: &Path, product: &ProductSpec) -> Result<(), String> {
    let choice = MessageDialog::new("¿Quieres iniciar fix my embed con Windows?")
        .title(TITLE)
        .detail("Se instalará para tu usuario y se abrirá al finalizar. Si eliges Sí, al iniciar sesión quedará en la bandeja del sistema.")
        .button(MessageButton::new("Sí, iniciar con Windows"))
        .button(MessageButton::default_action("No, solo instalar"))
        .button(MessageButton::cancel("Cancelar"))
        .show();
    let startup = match choice {
        Some(0) => true,
        Some(1) => false,
        _ => return Ok(()),
    };

    // Let Rune install the payload without launching a second tray instance.
    let output = Command::new(setup)
        .arg("--no-launch")
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "No se pudo instalar fix my embed.\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let root = win_install::installed_root(product).ok_or("No se encontró la instalación.")?;
    if let Err(e) = win_install::folders::programs()
        .ok_or_else(|| std::io::Error::other("No se encontró el menú Inicio."))
        .and_then(|dir| set_startup(&dir, startup))
    {
        MessageDialog::warning(
            "Se instaló la aplicación, pero no se pudo configurar el inicio con Windows.",
        )
        .detail(e.to_string())
        .title(TITLE)
        .show();
    }
    Command::new(root.join(EXE))
        .arg("--show")
        .spawn()
        .map_err(|e| format!("Se instaló la aplicación, pero no se pudo abrir: {e}"))?;
    Ok(())
}

fn set_startup(programs: &Path, enabled: bool) -> std::io::Result<()> {
    let name = format!("{APP_NAME}.lnk");
    let dir = programs.join("Startup");
    let link = dir.join(&name);
    if enabled {
        std::fs::create_dir_all(dir)?;
        std::fs::copy(programs.join(name), link)?;
    } else if link.try_exists()? {
        std::fs::remove_file(link)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_link_can_be_enabled_and_removed() {
        let dir = std::env::temp_dir().join(format!("fme-startup-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let link = dir.join("Startup/fix my embed.lnk");
        std::fs::write(dir.join("fix my embed.lnk"), "shortcut").unwrap();
        set_startup(&dir, false).unwrap();
        assert!(!link.exists());
        set_startup(&dir, true).unwrap();
        assert_eq!(std::fs::read_to_string(&link).unwrap(), "shortcut");
        set_startup(&dir, false).unwrap();
        assert!(!link.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
