//! Les ecrans que Windows utilise.
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;

pub struct Ecran {
    /// \\.\DISPLAYn
    pub nom: String,
    pub taille: (u32, u32),
    pub principal: bool,
}

/// Sans celui qui s'appelle `sauf` : l'ecran virtuel a deja sa place.
pub fn lister(sauf: &str) -> Vec<Ecran> {
    let mut tous = vec![];
    for i in 0.. {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0) }.as_bool() {
            break;
        }
        let nom = String::from_utf16_lossy(&d.DeviceName).trim_end_matches('\0').to_string();
        if !d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) || nom == sauf {
            continue;
        }
        let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let _ = unsafe { EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m) };
        tous.push(Ecran { nom, taille: (m.dmPelsWidth, m.dmPelsHeight), principal: d.StateFlags.contains(DISPLAY_DEVICE_PRIMARY_DEVICE) });
    }
    tous
}
