//! Empêche l'ordinateur de se mettre en veille pendant un déchargement ou une
//! re-vérification. Sans cela, un portable peut s'endormir au milieu d'une
//! longue copie et les disques USB se déconnectent.
//!
//! - Windows : `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`.
//!   Le réglage vaut pour le fil qui l'a demandé : la garde doit donc être
//!   créée et libérée dans le même fil (elle n'est pas `Send`).
//! - macOS : `caffeinate -i -m -s -w <pid>` (veille du système et des disques),
//!   arrêté à la fin. Si Bandua s'arrête brutalement, `-w` le fait s'arrêter
//!   tout seul.
//! - Linux : rien pour l'instant.
//!
//! L'écran, lui, peut s'éteindre. Fermer le capot d'un portable reste une
//! mise en veille forcée que rien ne peut empêcher.

use std::marker::PhantomData;

/// Tant que cette garde existe, le système ne se met pas en veille de lui-même.
pub struct KeepAwake {
    #[cfg(target_os = "macos")]
    child: Option<std::process::Child>,
    active: bool,
    _not_send: PhantomData<*const ()>,
}

#[cfg(windows)]
mod win {
    pub const ES_CONTINUOUS: u32 = 0x8000_0000;
    pub const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    #[link(name = "kernel32")]
    extern "system" {
        pub fn SetThreadExecutionState(flags: u32) -> u32;
    }
}

impl KeepAwake {
    pub fn new() -> Self {
        #[cfg(windows)]
        {
            let prev = unsafe { win::SetThreadExecutionState(win::ES_CONTINUOUS | win::ES_SYSTEM_REQUIRED) };
            KeepAwake { active: prev != 0, _not_send: PhantomData }
        }
        #[cfg(target_os = "macos")]
        {
            let child = std::process::Command::new("/usr/bin/caffeinate")
                .args(["-i", "-m", "-s", "-w", &std::process::id().to_string()])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
            let active = child.is_some();
            KeepAwake { child, active, _not_send: PhantomData }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            KeepAwake { active: false, _not_send: PhantomData }
        }
    }

    /// `true` si la mise en veille est effectivement bloquée sur ce système.
    pub fn active(&self) -> bool {
        self.active
    }
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.active {
            unsafe {
                win::SetThreadExecutionState(win::ES_CONTINUOUS);
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
