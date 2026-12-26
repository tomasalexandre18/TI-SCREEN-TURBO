use crate::langue::t;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ti_gestion::Branchement;

/// Pose la regle que le paquet installe normalement : la personne devant le PC peut se servir de la calculatrice.
/// Faux si c'est annule, ou si l'autorisation est refusee.
pub fn installer(arret: &AtomicBool, avance: impl Fn(f32)) -> Result<bool, String> {
    avance(0.5);
    let ordre = "printf '%s' \"$1\" > /etc/udev/rules.d/70-ti-screen-turbo.rules && udevadm control --reload && udevadm trigger --subsystem-match=usb --action=add";
    let s = Command::new("pkexec").args(["/bin/sh", "-c", ordre, "sh", REGLE]).stdin(Stdio::null()).status().map_err(|e| e.to_string())?;
    match s.code() {
        Some(0) => {}
        // fenetre fermee, ou mot de passe refuse
        Some(126 | 127) => return Ok(false),
        _ => return Err(t("Installation failed").into()),
    }
    let debut = Instant::now();
    while ti_gestion::chercher() == Branchement::SansPilote {
        if arret.load(Ordering::Relaxed) {
            return Ok(false);
        }
        if debut.elapsed().as_secs() > 5 {
            return Err(t("Plug the calculator back in").into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(true)
}

/// la meme que celle du paquet
const REGLE: &str = include_str!("../../../paquet/70-ti-screen-turbo.rules");
