//! Installe le pilote de TI seul : 13 Ko signes par TI, pris dans l'installateur officiel de TI Connect CE.
use crate::parsec::{SANS_CONSOLE, copie_sure, elever};
use crate::langue::{t, tf};
use crate::{kit, prefs};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ti_gestion::Branchement;
use windows::Win32::System::ApplicationInstallationAndServicing::*;
use windows::core::{HSTRING, PCWSTR, w};

pub const ORDRE: &str = "--installer-ti";
const ADRESSE: &str = "https://d13g8g4x8s9rc1.cloudfront.net/downloads/files/cdn/ti-connect/6.1/TIConnectCE-6.1.0.712.msi";
const EMPREINTE: &str = "599c2aaed11115b48872ee1ce03bd6456b2343b61c9aac695ab05336b7f8c49d";
const TAILLE: u64 = 94_042_624;
const INF: &str = "tiehdusb_winusb.inf";
const FICHIERS: [(&str, &str); 2] = [
    (INF, "9f4e9ff8588d3b075b9de5c1d5f6ef85577b0dbcdf24a2ce45fbd2af120833d4"),
    ("tiehdusb_winusb.cat", "2bef22071a7f35844431bd3baed83a8332dc4648f6c501093fab4a6a7fe9f200"),
];

/// Un outil de Windows, sans console.
fn outil(nom: &str) -> Command {
    let mut c = Command::new(Path::new(&std::env::var_os("SystemRoot").unwrap_or_default()).join("System32").join(nom));
    c.creation_flags(SANS_CONSOLE).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

fn bons(dossier: &Path) -> bool {
    FICHIERS.iter().all(|(n, e)| std::fs::read(dossier.join(n)).is_ok_and(|d| kit::sha256(&d) == *e))
}

/// Faux si c'est annule, ou si l'autorisation est refusee.
pub fn installer(arret: &AtomicBool, avance: impl Fn(f32)) -> Result<bool, String> {
    let dossier = prefs::dossier().join("pilote-ti");
    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    if !bons(&dossier) && !preparer(&dossier, arret, &avance)? {
        return Ok(false);
    }
    avance(1.);
    match elever(ORDRE, &dossier, arret)? {
        None => return Ok(false),
        Some(0) => {}
        Some(code) => return Err(tf("Windows refused the driver (code {})", &[&code])),
    }
    let debut = Instant::now();
    while ti_gestion::chercher() == Branchement::SansPilote {
        if debut.elapsed().as_secs() > 15 {
            return Err(t("Plug the calculator back in").into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(true)
}

/// Telecharge l'installateur, n'en garde que le pilote.
fn preparer(dossier: &Path, arret: &AtomicBool, avance: &impl Fn(f32)) -> Result<bool, String> {
    let (msi, cab) = (dossier.join("ti.msi"), dossier.join("ti.cab"));
    let r = (|| {
        if !telecharger(&msi, arret, avance)? {
            return Ok(false);
        }
        if std::fs::read(&msi).map_err(|e| e.to_string()).map(|d| kit::sha256(&d))? != EMPREINTE {
            return Err(t("The downloaded file is not the expected one").into());
        }
        extraire(&msi, &cab).map_err(|_| t("TI's installer could not be read"))?;
        let _ = outil("expand.exe").arg(&cab).arg("-F:tiehdusb_winusb.*").arg(dossier).status();
        if bons(dossier) { Ok(true) } else { Err(t("Driver not found in TI's installer").into()) }
    })();
    for f in [msi, cab] {
        let _ = std::fs::remove_file(f);
    }
    r
}

/// Par le `curl` de Windows : on suit la taille du fichier, et on peut l'arreter.
fn telecharger(msi: &PathBuf, arret: &AtomicBool, avance: &impl Fn(f32)) -> Result<bool, String> {
    let rate = |_| t("Download failed").to_string();
    let _ = std::fs::remove_file(msi);
    let mut c = outil("curl.exe").args(["-sfL", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "20", "-o"]).arg(msi).arg(ADRESSE).spawn().map_err(rate)?;
    loop {
        if let Some(s) = c.try_wait().map_err(rate)? {
            return if s.success() { Ok(true) } else { Err(t("Download failed").into()) };
        }
        if arret.load(Ordering::Relaxed) {
            let _ = c.kill();
            let _ = c.wait();
            return Ok(false);
        }
        avance(std::fs::metadata(msi).map_or(0., |m| m.len() as f32 / TAILLE as f32 * 0.95));
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Un `.msi` est une base de donnees : on y lit l'archive, sans rien lancer.
fn extraire(msi: &Path, cab: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let ok = |c: u32| if c == 0 { Ok(()) } else { Err(format!("msi : {c}")) };
    let mut sortie = std::fs::File::create(cab)?;
    let (mut base, mut vue, mut ligne) = (MSIHANDLE(0), MSIHANDLE(0), MSIHANDLE(0));
    let r = (|| unsafe {
        ok(MsiOpenDatabaseW(&HSTRING::from(msi), PCWSTR::null(), &mut base))?;
        ok(MsiDatabaseOpenViewW(base, w!("SELECT `Data` FROM `_Streams` WHERE `Name`='disk1.cab'"), &mut vue))?;
        ok(MsiViewExecute(vue, MSIHANDLE(0)))?;
        ok(MsiViewFetch(vue, &mut ligne))?;
        let mut b = vec![0u8; 1 << 20];
        loop {
            let mut n = b.len() as u32;
            ok(MsiRecordReadStream(ligne, 1, Some(windows::core::PSTR(b.as_mut_ptr())), &mut n))?;
            if n == 0 {
                return Ok(());
            }
            sortie.write_all(&b[..n as usize])?;
        }
    })();
    for h in [ligne, vue, base] {
        unsafe { MsiCloseHandle(h) };
    }
    r
}

/// La partie lancee en administrateur. Windows peut encore demander s'il faut faire confiance a TI.
pub fn administrateur(dossier: &Path) -> i32 {
    let chemins = FICHIERS.map(|(n, e)| (dossier.join(n), e));
    let fichiers = chemins.each_ref().map(|(p, e)| (p.as_path(), *e));
    match copie_sure(&fichiers, |d| outil("pnputil.exe").arg("/add-driver").arg(d.join(INF)).arg("/install").status()) {
        // 259 : deja la ; 3010 : redemarrage conseille
        Some(Ok(s)) => match s.code() { Some(0 | 259 | 3010) => 0, c => c.unwrap_or(1) },
        _ => 2,
    }
}

#[test]
#[ignore = "telecharge 94 Mo chez TI"]
fn pilote_pris_chez_ti() {
    let d = std::env::temp_dir().join("ti-screen-essai-pilote");
    let _ = std::fs::create_dir_all(&d);
    let vu = std::cell::Cell::new(0f32);
    assert_eq!(preparer(&d, &AtomicBool::new(false), &|p| vu.set(p.max(vu.get()))), Ok(true));
    assert!(vu.get() > 0.1 && bons(&d));
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
    assert_eq!(preparer(&d, &AtomicBool::new(true), &|_| ()), Ok(false));
    std::fs::remove_dir_all(&d).unwrap();
}
