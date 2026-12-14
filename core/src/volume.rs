//! Éjection de la carte une fois vérifiée.
//!
//! - macOS : `diskutil eject` sur le volume monté sous /Volumes.
//! - Windows : commande « Éjecter » de l'Explorateur sur la lettre du lecteur,
//!   puis on attend que le lecteur disparaisse.
//! - Linux : non géré pour l'instant.
//!
//! Le disque système n'est jamais éjecté.

use std::path::{Component, Path, PathBuf};

/// Point de montage macOS d'un chemin : /Volumes/NOM, ou rien si le chemin
/// n'est pas sur un volume externe.
pub fn mac_mount_point(p: &Path) -> Option<PathBuf> {
    let mut c = p.components();
    match (c.next(), c.next(), c.next()) {
        (Some(Component::RootDir), Some(Component::Normal(v)), Some(Component::Normal(name))) if v == "Volumes" => {
            Some(Path::new("/Volumes").join(name))
        }
        _ => None,
    }
}

/// Lettre de lecteur Windows d'un chemin (« E: »), ou rien.
pub fn win_drive(p: &str) -> Option<String> {
    let b = p.as_bytes();
    let b = if p.starts_with(r"\\?\") { &b[4..] } else { b };
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        .then(|| format!("{}:", (b[0] as char).to_ascii_uppercase()))
}

/// Éjecte le volume qui contient `path` (la carte). Bloquant, quelques secondes au plus.
pub fn eject(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let mp = mac_mount_point(path).ok_or_else(|| format!("{} n'est pas sur un volume externe", path.display()))?;
        let out = std::process::Command::new("/usr/sbin/diskutil")
            .arg("eject")
            .arg(&mp)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let drive = win_drive(&path.to_string_lossy()).ok_or_else(|| format!("{} : lecteur inconnu", path.display()))?;
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_ascii_uppercase();
        if drive == system {
            return Err(format!("{drive} est le disque système"));
        }
        let script = format!(
            "$d = (New-Object -ComObject Shell.Application).Namespace(17).ParseName('{drive}'); if ($d) {{ $d.InvokeVerb('Eject') }}"
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        // La commande ne dit pas si elle a réussi : on attend que le lecteur disparaisse
        let root = format!("{drive}\\");
        for _ in 0..40 {
            if !Path::new(&root).exists() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        Err(format!("{drive} est toujours présent (un fichier est peut-être encore ouvert)"))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = path;
        Err("éjection non gérée sur ce système".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_points() {
        assert_eq!(mac_mount_point(Path::new("/Volumes/A001_RED/A001.RDM")), Some(PathBuf::from("/Volumes/A001_RED")));
        assert_eq!(mac_mount_point(Path::new("/Volumes/CFAST")), Some(PathBuf::from("/Volumes/CFAST")));
        assert_eq!(mac_mount_point(Path::new("/Users/dom/carte")), None);
        assert_eq!(mac_mount_point(Path::new("/Volumes")), None);
        assert_eq!(win_drive(r"E:\A001_RED"), Some("E:".into()));
        assert_eq!(win_drive("f:/DCIM"), Some("F:".into()));
        assert_eq!(win_drive(r"\\?\G:\CLIP"), Some("G:".into()));
        assert_eq!(win_drive(r"\\serveur\partage"), None);
    }
}
